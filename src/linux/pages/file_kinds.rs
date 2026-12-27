//! The kinds of files in the shared MIME data, and which app opens each.
use crate::{
    catalog::{self, desktop_entry},
    control,
};
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    time::Duration,
};

const QUICK: Duration = Duration::from_secs(10);
/// More extensions than this say nothing more in one line.
const EXTENSIONS: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind {
    pub mime: String,
    pub name: String,
    /// Such as `.jpg .jpeg`.
    pub extensions: String,
    /// All of it in lower case, for the search.
    pub words: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub id: String,
    pub name: String,
    /// Every kind it says it can open.
    pub opens: Vec<String>,
}

/// What can open one kind, the usual one first.
#[derive(Clone, Debug)]
pub struct Choices {
    pub mime: String,
    pub usual: Option<String>,
    pub apps: Vec<App>,
}

/// A kind as a command takes it. Anything else could be read as an option.
fn valid(mime: &str) -> bool {
    let part = |part: &str| {
        !part.is_empty()
            && !part.starts_with('-')
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-._".contains(c))
    };
    mime.split_once('/')
        .is_some_and(|(media, sub)| part(media) && part(sub))
}

/// Adds the lines of one `globs2` file: `weight:kind:glob`.
fn read_globs(text: &str, found: &mut BTreeMap<String, Vec<String>>) {
    for line in text.lines().filter(|line| !line.starts_with('#')) {
        let mut fields = line.split(':').skip(1);
        let (Some(mime), Some(glob)) = (fields.next(), fields.next()) else {
            continue;
        };
        let Some(extension) = glob
            .strip_prefix('*')
            .filter(|end| end.starts_with('.') && !end.contains(['*', '?', '[']) && end.len() < 24)
        else {
            continue;
        };
        if !valid(mime) {
            continue;
        }
        let known = found.entry(mime.to_owned()).or_default();
        let extension = extension.to_lowercase();
        if !known.contains(&extension) && known.len() < EXTENSIONS {
            known.push(extension);
        }
    }
}

/// Such as `de_AT` and then `de`.
fn languages(locale: &str) -> Vec<String> {
    let full = locale.split(['.', '@']).next().unwrap_or_default();
    let short = full.split('_').next().unwrap_or_default();
    let mut found = vec![full.to_owned()];
    if short != full {
        found.push(short.to_owned());
    }
    found
}

fn locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .unwrap_or_default()
}

/// The name in words from the file of one kind, else the English one.
fn comment(xml: &str, languages: &[String]) -> Option<String> {
    let after = |start: &str| {
        let (_, rest) = xml.split_once(start)?;
        let (text, _) = rest.split_once("</comment>")?;
        Some(unescape(text))
    };
    languages
        .iter()
        .find_map(|language| after(&format!("<comment xml:lang=\"{language}\">")))
        .or_else(|| after("<comment>"))
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Every kind with an extension, by name. Takes a moment.
pub fn kinds() -> Vec<Kind> {
    read_kinds(&catalog::data_dirs(), &languages(&locale()))
}

fn read_kinds(folders: &[PathBuf], languages: &[String]) -> Vec<Kind> {
    let mime: Vec<PathBuf> = folders.iter().map(|folder| folder.join("mime")).collect();
    let mut globs = BTreeMap::new();
    for folder in &mime {
        if let Some(text) = read_text(&folder.join("globs2"), 2 << 20) {
            read_globs(&text, &mut globs);
        }
    }
    let mut kinds: Vec<_> = globs
        .into_iter()
        .map(|(kind, extensions)| {
            let name = mime
                .iter()
                .find_map(|folder| {
                    let file = folder.join(format!("{kind}.xml"));
                    comment(&read_text(&file, 256 << 10)?, languages)
                })
                .unwrap_or_else(|| kind.clone());
            let extensions = extensions.join(" ");
            let words = format!("{name} {extensions} {kind}").to_lowercase();
            Kind {
                mime: kind,
                name,
                extensions,
                words,
            }
        })
        .collect();
    kinds.sort_by_cached_key(|kind| (kind.name.to_lowercase(), kind.mime.clone()));
    kinds
}

fn read_text(path: &Path, most: u64) -> Option<String> {
    let small = std::fs::metadata(path).ok()?.len() <= most;
    small.then(|| std::fs::read_to_string(path).ok()).flatten()
}

/// The name of the usual app of each kind, or nothing when none is.
pub fn usual(kinds: Vec<String>) -> HashMap<String, String> {
    let index = desktop_entry::index();
    kinds
        .into_iter()
        .map(|kind| {
            let (usual, ids) = catalog::apps_for_type(&kind);
            let name = usual
                .then(|| index.by_id(&ids[0]))
                .flatten()
                .map(|entry| entry.name.clone());
            (kind, name.unwrap_or_default())
        })
        .collect()
}

pub fn choices(mime: String) -> Choices {
    let index = desktop_entry::index();
    let (usual, ids) = catalog::apps_for_type(&mime);
    let apps = ids
        .iter()
        .filter_map(|id| index.by_id(id))
        .map(|entry| App {
            id: entry.id.clone(),
            name: entry.name.clone(),
            opens: read_text(&entry.path, 512 << 10)
                .map(|text| declared(&text))
                .unwrap_or_default(),
        })
        .collect();
    Choices {
        mime,
        usual: usual.then(|| ids[0].clone()),
        apps,
    }
}

/// The kinds a launcher says it opens.
fn declared(launcher: &str) -> Vec<String> {
    let keys = desktop_entry::keys(launcher);
    let listed = keys.get("MimeType").copied().unwrap_or_default();
    let mut found: Vec<String> = Vec::new();
    for one in listed.split(';').map(str::trim) {
        if valid(one) && !found.iter().any(|known| known == one) {
            found.push(one.to_owned());
        }
    }
    found
}

/// Makes `id` the usual app of these kinds.
pub fn choose(kinds: &[String], id: &str) -> Result<(), String> {
    if !id.ends_with(".desktop") || id.starts_with('-') {
        return Err("This app cannot be chosen.".into());
    }
    let mut failed = 0;
    for kind in kinds.iter().filter(|kind| valid(kind)) {
        if control::run("gio", &["mime", kind, id], QUICK).is_err() {
            failed += 1;
        }
    }
    match failed {
        0 => Ok(()),
        _ if kinds.len() == 1 => Err("The app could not be made the usual one.".into()),
        failed => Err(format!("{failed} kinds could not be changed.")),
    }
}

#[cfg(test)]
#[path = "file_kinds/tests.rs"]
mod tests;
