//! The two ways a source is written down. Every change edits only the lines it
//! is about, so comments, unknown fields and the order stay as they were.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// One source on each line.
    Lines,
    /// Blocks of fields with a blank line between them.
    Blocks,
}

impl Format {
    pub fn of(path: &str) -> Self {
        if path.ends_with(".sources") {
            Self::Blocks
        } else {
            Self::Lines
        }
    }
}

/// One line, or one block.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// The first of its lines, counted from zero.
    pub id: usize,
    pub types: Vec<String>,
    pub uris: Vec<String>,
    pub suites: Vec<String>,
    pub components: Vec<String>,
    pub enabled: bool,
    /// Key files that are named. A key written into the block is `embedded`.
    pub signed_by: Vec<String>,
    pub embedded: bool,
    /// Set up to work without a key.
    pub trusted: bool,
    pub label: Option<String>,
}

impl Entry {
    pub fn has(&self, kind: &str) -> bool {
        self.types.iter().any(|each| each == kind)
    }
}

fn split(text: &str) -> Vec<String> {
    text.split_inclusive('\n').map(str::to_owned).collect()
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

/// A source line, also one that is commented out.
pub fn line(text: &str) -> Option<Entry> {
    let trimmed = text.trim();
    let body = trimmed.trim_start_matches('#').trim_start();
    let (kind, mut rest) = body.split_once(char::is_whitespace)?;
    if kind != "deb" && kind != "deb-src" {
        return None;
    }
    let mut entry = Entry {
        types: vec![kind.to_owned()],
        enabled: !trimmed.starts_with('#'),
        ..Entry::default()
    };
    rest = rest.trim_start();
    if let Some(inside) = rest.strip_prefix('[') {
        let (options, after) = inside.split_once(']')?;
        for option in options.split_whitespace() {
            match option.split_once('=') {
                Some(("signed-by", keys)) => {
                    entry.signed_by = keys.split(',').map(str::to_owned).collect();
                }
                Some(("trusted", "yes")) => entry.trusted = true,
                _ => {}
            }
        }
        rest = after;
    }
    let mut parts = rest.split_whitespace().take_while(|w| !w.starts_with('#'));
    let uri = parts.next()?;
    // Words in an ordinary comment are no address.
    if !["://", "file:/", "mirror:"].iter().any(|m| uri.contains(m)) {
        return None;
    }
    entry.uris = vec![uri.to_owned()];
    entry.suites = vec![parts.next()?.to_owned()];
    entry.components = parts.map(str::to_owned).collect();
    Some(entry)
}

/// The fields of one block: name, the lines it covers and its value.
struct Field {
    name: String,
    at: std::ops::Range<usize>,
    value: String,
}

fn fields(lines: &[String], block: std::ops::Range<usize>) -> Vec<Field> {
    let mut found: Vec<Field> = Vec::new();
    for at in block {
        let line = lines[at].trim_end();
        if line.starts_with('#') {
            continue;
        }
        if line.starts_with([' ', '\t']) {
            if let Some(field) = found.last_mut() {
                field.value.push('\n');
                field.value.push_str(line.trim());
                field.at.end = at + 1;
            }
        } else if let Some((name, value)) = line.split_once(':') {
            found.push(Field {
                name: name.to_ascii_lowercase(),
                at: at..at + 1,
                value: value.trim().to_owned(),
            });
        }
    }
    found
}

/// The blocks, which blank lines keep apart.
fn blocks(lines: &[String]) -> Vec<std::ops::Range<usize>> {
    let mut found = Vec::new();
    let mut start = None;
    for (at, line) in lines.iter().enumerate() {
        if line.trim().is_empty() {
            found.extend(start.take().map(|start| start..at));
        } else {
            start.get_or_insert(at);
        }
    }
    found.extend(start.map(|start| start..lines.len()));
    found
}

fn block(lines: &[String], range: std::ops::Range<usize>) -> Option<Entry> {
    let mut entry = Entry {
        id: range.start,
        enabled: true,
        ..Entry::default()
    };
    for field in fields(lines, range) {
        let value = field.value.as_str();
        match field.name.as_str() {
            "types" => entry.types = words(value),
            "uris" => entry.uris = words(value),
            "suites" => entry.suites = words(value),
            "components" => entry.components = words(value),
            "enabled" => entry.enabled = !value.eq_ignore_ascii_case("no"),
            "trusted" => entry.trusted = value.eq_ignore_ascii_case("yes"),
            "x-repolib-name" => entry.label = Some(value.to_owned()),
            "signed-by" if value.contains("BEGIN PGP") => entry.embedded = true,
            "signed-by" => {
                entry.signed_by = value
                    .split([' ', ',', '\n'])
                    .filter(|word| word.starts_with('/'))
                    .map(str::to_owned)
                    .collect();
            }
            _ => {}
        }
    }
    (!entry.types.is_empty() && !entry.uris.is_empty()).then_some(entry)
}

pub fn entries(format: Format, text: &str) -> Vec<Entry> {
    let lines = split(text);
    match format {
        Format::Lines => lines
            .iter()
            .enumerate()
            .filter_map(|(id, text)| line(text).map(|entry| Entry { id, ..entry }))
            .collect(),
        Format::Blocks => blocks(&lines)
            .into_iter()
            .filter_map(|range| block(&lines, range))
            .collect(),
    }
}

fn ending(line: &str) -> &str {
    &line[line.trim_end_matches(['\r', '\n']).len()..]
}

/// Changes the value of a field of the block at `id`, or adds the field at the
/// end of the block.
fn set_field(lines: &mut Vec<String>, id: usize, name: &str, value: &str) {
    let Some(range) = blocks(lines).into_iter().find(|range| range.start == id) else {
        return;
    };
    let field = fields(lines, range.clone())
        .into_iter()
        .find(|field| field.name == name.to_ascii_lowercase());
    match field {
        Some(field) => {
            let written = lines[field.at.start].split(':').next().unwrap_or(name);
            let new = format!("{written}: {value}{}", ending(&lines[field.at.end - 1]));
            lines.splice(field.at, [new]);
        }
        None => {
            let last = &mut lines[range.end - 1];
            if ending(last).is_empty() {
                last.push('\n');
            }
            lines.insert(range.end, format!("{name}: {value}\n"));
        }
    }
}

pub fn set_enabled(format: Format, text: &str, ids: &[usize], on: bool) -> String {
    let mut lines = split(text);
    // From the end, so that an added line does not move the ones still to do.
    for entry in entries(format, text).iter().rev() {
        if !ids.contains(&entry.id) || entry.enabled == on {
            continue;
        }
        match format {
            Format::Lines => {
                let line = &mut lines[entry.id];
                *line = if on {
                    line.trim_start_matches([' ', '\t', '#']).to_owned()
                } else {
                    format!("# {line}")
                };
            }
            Format::Blocks => {
                set_field(
                    &mut lines,
                    entry.id,
                    "Enabled",
                    if on { "yes" } else { "no" },
                );
            }
        }
    }
    lines.concat()
}

pub fn remove(format: Format, text: &str, ids: &[usize]) -> String {
    let mut lines = split(text);
    let ranges = match format {
        Format::Lines => ids.iter().map(|&id| id..id + 1).collect(),
        Format::Blocks => blocks(&lines),
    };
    let mut ranges: Vec<_> = ranges
        .into_iter()
        .filter(|range| ids.contains(&range.start) && range.end <= lines.len())
        .collect();
    ranges.sort_by_key(|range| range.start);
    for mut range in ranges.into_iter().rev() {
        // The blank line that kept a block apart goes with it.
        if format == Format::Blocks && lines.get(range.end).is_some_and(|l| l.trim().is_empty()) {
            range.end += 1;
        }
        lines.drain(range);
    }
    lines.concat()
}

/// Turns the packages with source code on or off for these entries.
pub fn set_source_code(format: Format, text: &str, ids: &[usize], on: bool) -> String {
    let all = entries(format, text);
    let mut lines = split(text);
    // Lines to add, after the ones that only change are done, so none moves.
    let mut added = Vec::new();
    for entry in all.iter().rev().filter(|entry| ids.contains(&entry.id)) {
        match format {
            Format::Blocks => {
                let mut types = entry.types.clone();
                if on && entry.has("deb") && !entry.has("deb-src") {
                    types.push("deb-src".into());
                } else if !on && entry.has("deb") {
                    types.retain(|kind| kind != "deb-src");
                }
                if types != entry.types {
                    set_field(&mut lines, entry.id, "Types", &types.join(" "));
                } else if !on && !entry.has("deb") && entry.enabled {
                    set_field(&mut lines, entry.id, "Enabled", "no");
                }
            }
            Format::Lines if !on => {
                if entry.has("deb-src") && entry.enabled {
                    lines[entry.id] = format!("# {}", lines[entry.id]);
                }
            }
            Format::Lines => {
                if !entry.has("deb") || !entry.enabled {
                    continue;
                }
                let same = |other: &&Entry| {
                    other.has("deb-src") && other.uris == entry.uris && other.suites == entry.suites
                };
                let found: Vec<_> = all.iter().filter(same).collect();
                if found.iter().any(|other| other.enabled) {
                    continue;
                }
                if let Some(other) = found.first() {
                    lines[other.id] = lines[other.id]
                        .trim_start_matches([' ', '\t', '#'])
                        .to_owned();
                } else {
                    let copy = lines[entry.id].trim_start().replacen("deb", "deb-src", 1);
                    added.push((entry.id, copy));
                }
            }
        }
    }
    // The last place first.
    for (after, copy) in added {
        if ending(&lines[after]).is_empty() {
            lines[after].push('\n');
        }
        lines.insert(after + 1, copy);
    }
    lines.concat()
}

/// Adds or takes away one component, such as the one with test packages.
pub fn set_component(format: Format, text: &str, ids: &[usize], name: &str, on: bool) -> String {
    let mut lines = split(text);
    for entry in entries(format, text).iter().rev() {
        let has = entry.components.iter().any(|each| each == name);
        if !ids.contains(&entry.id) || has == on {
            continue;
        }
        match format {
            Format::Blocks => {
                let mut components = entry.components.clone();
                if on {
                    components.push(name.into());
                } else {
                    components.retain(|each| each != name);
                }
                set_field(&mut lines, entry.id, "Components", &components.join(" "));
            }
            Format::Lines => {
                let line = lines[entry.id].clone();
                // A comment after the line stays where it is.
                let body = line.trim_start_matches([' ', '\t', '#']);
                let start = line.len() - body.len();
                let end = start + body.find(" #").unwrap_or(body.trim_end().len());
                let (head, tail) = line.split_at(end);
                let head = head.trim_end();
                let space = &line[head.len()..end];
                lines[entry.id] = if on {
                    format!("{head} {name}{space}{tail}")
                } else {
                    let at = head.rfind(&format!(" {name}"));
                    let Some(at) = at else { continue };
                    let after = &head[at + name.len() + 1..];
                    format!("{}{after}{space}{tail}", &head[..at])
                };
            }
        }
    }
    lines.concat()
}

/// Puts another server in the place of `from`.
pub fn set_uri(format: Format, text: &str, ids: &[usize], from: &str, to: &str) -> String {
    let mut lines = split(text);
    for entry in entries(format, text).iter().rev() {
        if !ids.contains(&entry.id) {
            continue;
        }
        match format {
            Format::Lines => {
                lines[entry.id] = lines[entry.id].replacen(from, to, 1);
            }
            Format::Blocks => {
                let uris: Vec<_> = entry
                    .uris
                    .iter()
                    .map(|uri| if uri == from { to } else { uri })
                    .collect();
                set_field(&mut lines, entry.id, "URIs", &uris.join(" "));
            }
        }
    }
    lines.concat()
}

/// Only these entries, switched on, to be tried on their own.
pub fn only(format: Format, text: &str, ids: &[usize]) -> String {
    let on = set_enabled(format, text, ids, true);
    let found = entries(format, &on);
    // Switching on may have added no line, so the places are the same.
    let lines = split(&on);
    let mut kept = String::new();
    for entry in found.iter().filter(|entry| ids.contains(&entry.id)) {
        let range = match format {
            Format::Lines => entry.id..entry.id + 1,
            Format::Blocks => match blocks(&lines).into_iter().find(|r| r.start == entry.id) {
                Some(range) => range,
                None => continue,
            },
        };
        kept.push_str(lines[range].concat().trim_end());
        kept.push_str(if format == Format::Blocks {
            "\n\n"
        } else {
            "\n"
        });
    }
    kept
}
