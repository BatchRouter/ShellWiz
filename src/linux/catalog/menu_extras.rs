//! What an app offers in its menu: its own tasks and the files it opened.
use super::recent::{self, attribute, local, read_text};
use super::*;

const MOST_RECENT: usize = 6;
const MOST_TASKS: usize = 8;

/// Tasks as their names and ids, and recent files, the newest first.
pub fn menu_extras(path: &Path) -> (Vec<(String, String)>, Vec<PathBuf>) {
    let env = Environment::current();
    let Some(desktop) = desktop_entry::read(path, "", &env) else {
        return Default::default();
    };
    let tasks = read_text(path, 256 * 1024)
        .map(|text| desktop_entry::actions(&text, &env))
        .unwrap_or_default();
    let tasks = tasks
        .into_iter()
        .take(MOST_TASKS)
        .map(|task| (task.name, task.id))
        .collect();
    (tasks, recent(&desktop))
}

/// Starts one task of an app.
pub fn run_task(entry: &Entry, id: &str) -> Result<(), String> {
    let env = Environment::current();
    let gone = || format!("{} no longer offers this task.", entry.label);
    let mut desktop = desktop_entry::read(&entry.path, "", &env).ok_or_else(gone)?;
    let text = read_text(&entry.path, 256 * 1024).ok_or_else(gone)?;
    let task = desktop_entry::actions(&text, &env)
        .into_iter()
        .find(|task| task.id == id)
        .ok_or_else(gone)?;
    desktop.exec = task.exec;
    let line = launch_line(&desktop, &env.path)?;
    run_entry(&desktop, line, &entry.label)
}

fn recent(desktop: &DesktopEntry) -> Vec<PathBuf> {
    let files = opened_by(&recent::list(), &desktop.name, &desktop.program);
    files
        .into_iter()
        .filter(|file| file.is_file())
        .take(MOST_RECENT)
        .collect()
}

/// The local files in `recently-used.xbel` that this app opened, newest first.
fn opened_by(list: &str, name: &str, program: &str) -> Vec<PathBuf> {
    let mut found: Vec<(String, PathBuf)> = list
        .split("<bookmark ")
        .skip(1)
        .filter_map(|bookmark| {
            let file = local(&attribute(bookmark, "href")?)?;
            let when = bookmark
                .split("<bookmark:application ")
                .skip(1)
                .filter(|app| is_app(app, name, program))
                .map(|app| attribute(app, "modified").unwrap_or_default())
                .max()?;
            Some((when, file))
        })
        .collect();
    // The times are all written the same way, so their text sorts by time.
    found.sort_by(|one, other| other.0.cmp(&one.0));
    found.into_iter().map(|(_, file)| file).collect()
}

fn is_app(application: &str, name: &str, program: &str) -> bool {
    let called = attribute(application, "name").unwrap_or_default();
    let exec = attribute(application, "exec").unwrap_or_default();
    let started = exec
        .trim_matches('\'')
        .split_whitespace()
        .next()
        .and_then(|word| word.rsplit('/').next())
        .unwrap_or_default();
    called.eq_ignore_ascii_case(name)
        || (!program.is_empty() && (called.eq_ignore_ascii_case(program) || started == program))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bookmark(file: &str, app: &str, exec: &str, when: &str) -> String {
        format!(
            "<bookmark href=\"{file}\" modified=\"x\"><info><metadata>\
             <bookmark:applications><bookmark:application name=\"{app}\" \
             exec=\"&apos;{exec} %u&apos;\" modified=\"{when}\" count=\"1\"/>\
             </bookmark:applications></metadata></info></bookmark>\n"
        )
    }

    #[test]
    fn only_the_files_of_this_app_come_newest_first() {
        let list = [
            bookmark(
                "file:///a/old.txt",
                "Text Editor",
                "xed",
                "2026-01-01T10:00:00Z",
            ),
            bookmark(
                "file:///a/other.png",
                "Viewer",
                "xviewer",
                "2026-05-01T10:00:00Z",
            ),
            bookmark(
                "file:///a/new%20%26%20%C3%A5.txt",
                "xed",
                "/usr/bin/xed",
                "2026-03-01T10:00:00Z",
            ),
            bookmark(
                "sftp://host/far.txt",
                "Text Editor",
                "xed",
                "2026-04-01T10:00:00Z",
            ),
        ]
        .concat();
        let found = opened_by(&list, "Text Editor", "xed");
        assert_eq!(
            found,
            [PathBuf::from("/a/new & å.txt"), PathBuf::from("/a/old.txt")]
        );
        assert!(opened_by("<xbel></xbel>", "Text Editor", "xed").is_empty());
        assert!(opened_by("<bookmark href=\"", "Text Editor", "xed").is_empty());
    }
}
