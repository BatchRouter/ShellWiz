//! What the search can do on systems without the Linux parts.
use super::content::{Ask, Offer, Shared};
use super::programs::Program;
use crate::{Action, tasks::Task, tasks::ops};

/// Only programs with a window are known here.
pub struct Windows(Vec<Task>);

impl From<&[Task]> for Windows {
    fn from(tasks: &[Task]) -> Self {
        Self(tasks.to_vec())
    }
}

pub fn programs(windows: Windows) -> Vec<Program> {
    let mut programs: Vec<Program> = Vec::new();
    for task in windows.0 {
        if task.pid == std::process::id() || task.app.is_empty() {
            continue;
        }
        if super::programs::part_of_the_system(&task.app) {
            continue;
        }
        let at = match programs.iter().position(|program| program.name == task.app) {
            Some(at) => at,
            None => {
                programs.push(Program::named(&task.app));
                programs.len() - 1
            }
        };
        programs[at].windows.push(task.title.clone());
        programs[at].tasks.push(task);
    }
    programs
}

/// The text inside files is not searched here yet.
pub fn content_tool() -> bool {
    false
}

pub fn inside(
    _: Ask,
    _: Vec<std::path::PathBuf>,
    _: std::sync::Arc<std::sync::atomic::AtomicBool>,
    _: Shared,
    _: impl Fn() + Send + 'static,
) {
}

pub fn index_offer() -> Option<Offer> {
    None
}

pub fn make_index(_: &Offer) -> bool {
    false
}

/// Asks the windows to close, which the caller does with the action, or ends
/// the programs behind them.
pub fn end(program: &Program, force: bool) -> Result<Option<Action>, String> {
    if force {
        for task in &program.tasks {
            ops::prepare_end(task)?.finish()?;
        }
        return Ok(None);
    }
    let ids = program.tasks.iter().map(|task| (task.id, task.pid));
    Ok(Some(Action::CloseGroup(ids.collect())))
}

pub fn start(line: &[String], terminal: bool) -> Result<(), String> {
    let [name, arguments @ ..] = line else {
        return Err("There is nothing to start.".into());
    };
    let mut command = std::process::Command::new(program(name)?);
    command.args(arguments);
    if let Some(home) = std::env::home_dir() {
        command.current_dir(home);
    }
    #[cfg(windows)]
    if terminal {
        use std::os::windows::process::CommandExt;
        const NEW_CONSOLE: u32 = 0x10;
        command.creation_flags(NEW_CONSOLE);
    }
    #[cfg(not(windows))]
    let _ = terminal;
    command
        .spawn()
        .map(drop)
        .map_err(|error| format!("{name} could not start: {error}."))
}

/// The file of a program. Only programs, because Windows runs scripts through
/// its shell.
fn program(name: &str) -> Result<std::path::PathBuf, String> {
    use std::path::{Path, PathBuf};
    let mut file = PathBuf::from(name);
    if cfg!(windows) && file.extension().is_none() {
        file.set_extension("exe");
    }
    let allowed = !cfg!(windows)
        || file
            .extension()
            .is_some_and(|end| end.eq_ignore_ascii_case("exe") || end.eq_ignore_ascii_case("com"));
    let found = if Path::new(name).components().count() > 1 {
        Some(file).filter(|file| file.is_file())
    } else {
        let folders = std::env::var_os("PATH").unwrap_or_default();
        std::env::split_paths(&folders)
            .map(|folder| folder.join(&file))
            .find(|file| file.is_file())
    };
    found
        .filter(|_| allowed)
        .ok_or_else(|| format!("There is no program called “{name}”."))
}

pub fn dark() -> Option<bool> {
    None
}

pub fn set_dark(_: bool) -> Result<(), String> {
    Err("This is not available here.".into())
}

pub fn trash_count() -> Option<usize> {
    None
}

pub fn empty_trash() -> Result<(), String> {
    Err("This is not available here.".into())
}
