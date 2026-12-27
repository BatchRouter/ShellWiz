//! Opening files in an app of the person's choice.
use super::*;

/// Starts the app of a desktop file with the files as its arguments.
pub fn open_files(entry: &Entry, files: &[PathBuf]) -> Result<(), String> {
    let env = Environment::current();
    let cannot = || format!("{} cannot open files this way.", entry.label);
    let desktop = desktop_entry::read(&entry.path, "", &env).ok_or_else(cannot)?;
    for line in desktop_entry::command_lines(&desktop, files)? {
        let line = in_place(&desktop, line, &env.path)?;
        run_entry(&desktop, line, &entry.label)?;
    }
    Ok(())
}

/// Starts one command line of an entry, in its folder.
pub(super) fn run_entry(
    desktop: &DesktopEntry,
    line: Vec<String>,
    label: &str,
) -> Result<(), String> {
    let mut command = Command::new(&line[0]);
    command.args(&line[1..]);
    if let Some(folder) = [Some(PathBuf::from(&desktop.working_dir)), home()]
        .into_iter()
        .flatten()
        .find(|folder| folder.is_absolute() && folder.is_dir())
    {
        command.current_dir(folder);
    }
    start(command, label).map(drop)
}

/// The full program path and arguments, inside a terminal when the app needs one.
pub(super) fn launch_line(desktop: &DesktopEntry, path: &[PathBuf]) -> Result<Vec<String>, String> {
    in_place(desktop, desktop_entry::command_line(desktop)?, path)
}

fn in_place(
    desktop: &DesktopEntry,
    mut line: Vec<String>,
    path: &[PathBuf],
) -> Result<Vec<String>, String> {
    let name = &desktop.name;
    let program = find_program(&line[0], path).ok_or_else(|| {
        let missing = line[0].rsplit('/').next().unwrap_or_default();
        format!("{name} could not start. The program “{missing}” is not installed.")
    })?;
    line[0] = program.to_string_lossy().into_owned();
    if desktop.terminal {
        let mut terminal = terminal(path)
            .ok_or_else(|| format!("{name} needs a terminal, and none was found."))?;
        terminal.append(&mut line);
        line = terminal;
    }
    Ok(line)
}
