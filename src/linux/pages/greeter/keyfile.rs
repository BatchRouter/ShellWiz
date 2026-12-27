//! Reading and writing the settings files of the sign-in screen.

fn header(line: &str) -> Option<&str> {
    line.trim_end().strip_prefix('[')?.strip_suffix(']')
}

fn entry(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start();
    if line.starts_with('#') {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    Some((key.trim_end(), value.trim_start().trim_end_matches('\r')))
}

/// Whether the program that reads the file accepts every line of it.
pub(super) fn readable(text: &str) -> bool {
    let mut inside = false;
    text.lines().all(|line| {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            true
        } else if header(line).is_some() {
            inside = true;
            true
        } else {
            inside && line.contains('=')
        }
    })
}

/// Every `section, key, value`, in the order of the file.
pub(super) fn entries(text: &str) -> impl Iterator<Item = (&str, &str, &str)> {
    let mut section = "";
    text.lines().filter_map(move |line| {
        if let Some(name) = header(line) {
            section = name;
            return None;
        }
        entry(line).map(|(key, value)| (section, key, value))
    })
}

pub(super) fn get<'a>(text: &'a str, section: &str, key: &str) -> Option<&'a str> {
    entries(text)
        .filter(|(at, name, _)| *at == section && *name == key)
        .last()
        .map(|(_, _, value)| value)
}

/// Changes one key and leaves every other line alone. `None` removes it.
pub(super) fn set(text: &str, section: &str, key: &str, value: Option<&str>) -> String {
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_owned).collect();
    let mut at = "";
    let mut found = Vec::new();
    // Where a new line of the section goes.
    let mut end = None;
    for (index, line) in text.split_inclusive('\n').enumerate() {
        let line = line.trim_end_matches(['\n', '\r']);
        if let Some(name) = header(line) {
            at = name;
        } else if at == section && entry(line).is_some_and(|(name, _)| name == key) {
            found.push(index);
        }
        if at == section && !line.trim().is_empty() && !line.trim_start().starts_with('#') {
            end = Some(index);
        }
    }
    match (value, found.last()) {
        (None, _) => {
            for index in found.into_iter().rev() {
                lines.remove(index);
            }
        }
        // The last line of a key is the one that counts.
        (Some(value), Some(&index)) => lines[index] = format!("{key}={value}\n"),
        (Some(value), None) => {
            if let Some(last) = lines.last_mut().filter(|last| !last.ends_with('\n')) {
                last.push('\n');
            }
            match end {
                Some(index) => lines.insert(index + 1, format!("{key}={value}\n")),
                None => {
                    if lines.last().is_some_and(|line| !line.trim().is_empty()) {
                        lines.push("\n".into());
                    }
                    lines.push(format!("[{section}]\n{key}={value}\n"));
                }
            }
        }
    }
    lines.concat()
}

pub(super) fn escape(value: &str) -> String {
    let value = value.replace('\\', "\\\\");
    match value.strip_prefix(' ') {
        Some(rest) => format!("\\s{rest}"),
        None => value,
    }
}

pub(super) fn unescape(value: &str) -> String {
    let mut out = String::new();
    let mut letters = value.chars();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            out.push(letter);
            continue;
        }
        match letters.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}
