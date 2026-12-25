//! What an app offers in its menu: its own tasks and the files it opened.
use super::*;

const MOST_RECENT: usize = 6;
const MOST_TASKS: usize = 8;
const LARGEST_LIST: u64 = 8 * 1024 * 1024;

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

fn read_text(path: &Path, most: u64) -> Option<String> {
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(most)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

/// The list is not read at all while the person has recent files turned off.
fn recent(desktop: &DesktopEntry) -> Vec<PathBuf> {
    let off = |desktop: &str| {
        let schema = format!("org.{desktop}.desktop.privacy");
        setting(&schema, "remember-recent-files").as_deref() == Some("false")
    };
    if ["cinnamon", "gnome"].into_iter().any(off) {
        return Vec::new();
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .or_else(|| home().map(|home| home.join(".local/share")));
    let text = data.and_then(|data| read_text(&data.join("recently-used.xbel"), LARGEST_LIST));
    let files = opened_by(&text.unwrap_or_default(), &desktop.name, &desktop.program);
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

/// The value of an attribute inside the tag that `text` starts in.
fn attribute(text: &str, name: &str) -> Option<String> {
    let tag = text.split('>').next()?;
    let start = tag.find(&format!("{name}=\""))? + name.len() + 2;
    let value = tag.get(start..)?.split('"').next()?;
    Some(
        value
            .replace("&apos;", "'")
            .replace("&quot;", "\"")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&"),
    )
}

/// The path of a `file://` address.
fn local(address: &str) -> Option<PathBuf> {
    let path = address.strip_prefix("file://")?;
    if !path.starts_with('/') {
        return None;
    }
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        let coded = (byte == b'%')
            .then(|| tail.get(..2))
            .flatten()
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        match coded {
            Some(coded) => {
                bytes.push(coded);
                rest = &tail[2..];
            }
            None => {
                bytes.push(byte);
                rest = tail;
            }
        }
    }
    Some(PathBuf::from(OsString::from_vec(bytes)))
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
