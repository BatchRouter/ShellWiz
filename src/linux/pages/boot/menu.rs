//! What GRUB's list holds, and the lines of its settings.

/// How much a person has to do with an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    System,
    /// Behind another entry, such as an older kernel.
    Older,
    Recovery,
    /// Starts no system: a memory test or the settings of the mainboard.
    Tool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// With the ids of the entries it is behind, as GRUB wants it.
    pub id: String,
    pub title: String,
    pub kind: Kind,
}

/// The text of a shell word that starts with `'`, and what follows it.
fn quoted(text: &str) -> Option<(String, &str)> {
    let mut rest = text.strip_prefix('\'')?;
    let mut found = String::new();
    loop {
        let (part, after) = rest.split_once('\'')?;
        found += part;
        // A quotation mark inside is written as '\''.
        match after.strip_prefix("\\''") {
            Some(more) => {
                found.push('\'');
                rest = more;
            }
            None => return Some((found, after)),
        }
    }
}

/// The title and id in a line that starts with `menuentry` or `submenu`.
fn named(line: &str) -> Option<(String, Option<String>)> {
    let line = line.trim_start();
    let line = line
        .strip_prefix("menuentry ")
        .or_else(|| line.strip_prefix("submenu "))?;
    let (title, rest) = quoted(line.trim_start())?;
    let id = rest
        .split_once("menuentry_id_option")
        .and_then(|(_, rest)| quoted(rest.trim_start()));
    Some((title, id.map(|(id, _)| id)))
}

/// The titles in such lines.
pub fn titles(lines: &str) -> Vec<String> {
    let named = lines.lines().filter_map(named);
    named.map(|(title, _)| title).collect()
}

/// Only these need no care in the settings file, and GRUB makes no others.
fn plain(id: &str) -> bool {
    let letter = |byte: u8| byte.is_ascii_alphanumeric() || b"._:/+-".contains(&byte);
    !id.is_empty() && id.bytes().all(letter)
}

/// The entries of `grub.cfg`, without those that have no id.
pub fn entries(text: &str) -> Vec<Entry> {
    let mut found = Vec::new();
    // The ids of the open braces, and whether they can be named.
    let mut open: Vec<Option<String>> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line == "}" {
            open.pop();
        } else if let Some((title, id)) = named(line) {
            let id = id.filter(|id| plain(id));
            let path: Option<Vec<&str>> = open.iter().map(Option::as_deref).collect();
            if let (true, Some(mut path), Some(id)) = (line.starts_with("menuentry"), path, &id) {
                let kind = if id == "uefi-firmware" || id.contains("memtest") {
                    Kind::Tool
                } else if id.contains("-recovery-") {
                    Kind::Recovery
                } else if path.is_empty() {
                    Kind::System
                } else {
                    Kind::Older
                };
                path.push(id);
                found.push(Entry {
                    id: path.join(">"),
                    title,
                    kind,
                });
            }
            if line.ends_with('{') {
                open.push(id);
            }
        }
    }
    // The drive only matters when two of them have the same name.
    let short: Vec<_> = found
        .iter()
        .map(|entry| match entry.title.split_once(" (on /dev/") {
            Some((name, _)) => name.to_owned(),
            None => entry.title.clone(),
        })
        .collect();
    for (entry, name) in found.iter_mut().zip(&short) {
        if short.iter().filter(|other| *other == name).count() == 1 {
            entry.title.clone_from(name);
        }
    }
    found
}

/// The settings with `key` set to `value`. The last line with a key counts, so
/// that one changes and everything else stays as it is.
pub fn set(text: &str, key: &str, value: &str) -> String {
    let line = if plain(value) {
        format!("{key}={value}")
    } else {
        format!("{key}=\"{value}\"")
    };
    let mut lines: Vec<&str> = text.lines().collect();
    let has = |line: &&str| {
        let line = line.trim_start();
        let line = line.strip_prefix("export ").unwrap_or(line).trim_start();
        line.strip_prefix(key)
            .is_some_and(|rest| rest.starts_with('='))
    };
    match lines.iter().rposition(has) {
        Some(at) => lines[at] = &line,
        None => lines.push(&line),
    }
    lines.join("\n") + "\n"
}
