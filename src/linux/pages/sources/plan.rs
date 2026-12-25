//! What has to be written for one change, worked out from what was read.
use super::format::{self, Entry, Format};
use super::{
    Family, KEYRINGS, LIST, PARTS, Setup, Source, TEST_PACKAGES, of_mint, root, system_entries,
    under,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// A file as it was and as it shall be. `None` is no file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Write {
    pub(super) path: String,
    pub(super) old: Option<String>,
    pub(super) new: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub(super) writes: Vec<Write>,
    /// The sources to try, in each way of writing.
    pub(super) lines: String,
    pub(super) blocks: String,
    /// A key file to copy, and where to.
    pub(super) key: Option<(PathBuf, String)>,
}

impl Plan {
    fn change(&mut self, setup: &Setup, file: &str, new: String) {
        let old = setup.files.get(file).cloned();
        if old.as_deref() == Some(&new) {
            return;
        }
        // A file of its own with no source left goes away.
        let empty = format::entries(Format::of(file), &new).is_empty() && file != LIST;
        self.writes.push(Write {
            path: file.to_owned(),
            old,
            new: (!empty).then_some(new),
        });
    }

    fn check(&mut self, file: &str, new: &str, ids: &[usize]) {
        let format = Format::of(file);
        let text = format::only(format, new, ids);
        match format {
            Format::Lines => self.lines.push_str(&text),
            Format::Blocks => self.blocks.push_str(&text),
        }
    }
}

pub fn switch(setup: &Setup, source: &Source, on: bool) -> Plan {
    let mut plan = Plan::default();
    if let Some(text) = setup.files.get(&source.file) {
        let format = Format::of(&source.file);
        let new = format::set_enabled(format, text, &source.ids, on);
        if on {
            plan.check(&source.file, &new, &source.ids);
        }
        plan.change(setup, &source.file, new);
    }
    plan
}

pub fn remove(setup: &Setup, source: &Source) -> Plan {
    let mut plan = Plan::default();
    if let Some(text) = setup.files.get(&source.file) {
        let format = Format::of(&source.file);
        let mut ids = source.ids.clone();
        let others = setup.sources.iter().any(|other| {
            other != source && other.file == source.file && other.address == source.address
        });
        if !others {
            let code = format::entries(format, text).into_iter();
            ids.extend(
                code.filter(|e| !e.has("deb") && e.uris.first() == Some(&source.address))
                    .map(|e| e.id),
            );
        }
        plan.change(setup, &source.file, format::remove(format, text, &ids));
    }
    plan
}

/// Changes every file with sources of the system.
fn each_system_file(
    setup: &Setup,
    mut edit: impl FnMut(&str, &str, &[usize], &mut Plan) -> String,
) -> Plan {
    let mut plan = Plan::default();
    let entries = system_entries(setup);
    for (file, text) in &setup.files {
        let ids: Vec<_> = entries
            .iter()
            .filter(|(f, _)| f == file)
            .map(|(_, e)| e.id)
            .collect();
        if !ids.is_empty() {
            let new = edit(file, text, &ids, &mut plan);
            plan.change(setup, file, new);
        }
    }
    plan
}

/// The places of the entries that are on in the new text and fit `wanted`.
fn places(file: &str, new: &str, wanted: impl Fn(&Entry) -> bool) -> Vec<usize> {
    let entries = format::entries(Format::of(file), new);
    let found = entries.iter().filter(|e| e.enabled && wanted(e));
    found.map(|e| e.id).collect()
}

pub fn set_source_code(setup: &Setup, on: bool) -> Plan {
    let addresses: Vec<_> = setup.sources.iter().filter(|s| s.system).collect();
    each_system_file(setup, |file, text, ids, plan| {
        let new = format::set_source_code(Format::of(file), text, ids, on);
        if on {
            let code = places(file, &new, |e| {
                e.has("deb-src") && addresses.iter().any(|s| e.uris.contains(&s.address))
            });
            plan.check(file, &new, &code);
        }
        new
    })
}

pub fn set_test_packages(setup: &Setup, on: bool) -> Plan {
    each_system_file(setup, |file, text, ids, plan| {
        let format = Format::of(file);
        let mint: Vec<_> = format::entries(format, text)
            .iter()
            .filter(|e| ids.contains(&e.id) && of_mint(e))
            .map(|e| e.id)
            .collect();
        let new = format::set_component(format, text, &mint, TEST_PACKAGES, on);
        if on {
            let changed = places(file, &new, of_mint);
            plan.check(file, &new, &changed);
        }
        new
    })
}

pub fn set_server(setup: &Setup, family: &Family, to: &str) -> Plan {
    each_system_file(setup, |file, text, ids, plan| {
        let format = Format::of(file);
        let from = family.current.as_str();
        let theirs: Vec<_> = format::entries(format, text)
            .iter()
            .filter(|e| {
                ids.contains(&e.id)
                    && e.uris.iter().any(|u| u == from)
                    && !e.suites.iter().any(|s| s.contains("security"))
            })
            .map(|e| e.id)
            .collect();
        let new = format::set_uri(format, text, &theirs, from, to);
        let changed = places(file, &new, |e| theirs.contains(&e.id));
        plan.check(file, &new, &changed);
        new
    })
}

/// What a person typed to add.
#[derive(Debug, PartialEq, Eq)]
pub enum Add {
    Plan(Plan),
    Ppa(String),
    /// The line names no key, so a file with one has to be chosen.
    NeedsKey,
}

pub(super) fn ppa(text: &str) -> bool {
    let part = |part: &str| {
        part.starts_with(|c: char| c.is_ascii_alphanumeric())
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-_".contains(c))
    };
    let mut parts = text.split('/');
    let owner = parts.next().unwrap_or_default();
    part(owner) && parts.next().is_none_or(part) && parts.next().is_none()
}

/// A name for new files, from the address.
fn slug(address: &str) -> String {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let rest = rest.rsplit('@').next().unwrap_or(rest);
    let mut slug = String::new();
    for letter in rest.chars().take(60) {
        if letter.is_ascii_alphanumeric() {
            slug.push(letter.to_ascii_lowercase());
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_matches('-').to_owned()
}

/// The ending that the content of a key file asks for.
fn key_kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"-----BEGIN PGP PUBLIC KEY BLOCK") {
        Some("asc")
    } else if bytes.first().is_some_and(|b| b & 0x80 != 0) {
        Some("gpg")
    } else {
        None
    }
}

fn read_key(path: &Path) -> Result<&'static str, String> {
    let wrong = "That file is not a key.";
    let small = fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() < 1 << 20);
    let bytes = small.then(|| fs::read(path).ok()).flatten();
    bytes
        .and_then(|bytes| key_kind(&bytes))
        .ok_or_else(|| wrong.into())
}

pub fn add(setup: &Setup, typed: &str, key: Option<&Path>) -> Result<Add, String> {
    let typed = typed.trim();
    let wrong = "Paste one line that starts with deb, or ppa:owner/name.";
    if typed.chars().any(char::is_control) {
        return Err(wrong.into());
    }
    if let Some(name) = typed.strip_prefix("ppa:") {
        return match (ppa(name), setup.ppa) {
            (false, _) => Err(wrong.into()),
            (true, false) => Err("This computer cannot add that kind of address.".into()),
            (true, true) => Ok(Add::Ppa(typed.to_owned())),
        };
    }
    let entry = format::line(typed).filter(|e| e.enabled).ok_or(wrong)?;
    let address = entry.uris[0].clone();
    if entry.trusted {
        return Err("A line that skips the check of the key is not added.".into());
    }
    let listed = setup.files.iter().any(|(file, text)| {
        format::entries(Format::of(file), text).iter().any(|e| {
            e.enabled
                && e.types == entry.types
                && e.uris.contains(&address)
                && e.suites.contains(&entry.suites[0])
        })
    });
    if listed {
        return Err("This source is already set up.".into());
    }
    let name = slug(&address);
    let free = |path: &dyn Fn(u32) -> String| {
        (1..100)
            .map(path)
            .find(|p| !setup.files.contains_key(p) && !under(&root(), p).exists())
            .ok_or_else(|| "A new file could not be named.".to_owned())
    };
    let numbered = |folder: &str, ending: &str, number: u32| match number {
        1 => format!("{folder}/{name}.{ending}"),
        _ => format!("{folder}/{name}-{number}.{ending}"),
    };
    let file = free(&|n| numbered(PARTS, "list", n))?;
    let mut line = typed.to_owned();
    let mut copy = None;
    if entry.signed_by.is_empty() {
        let Some(path) = key else {
            return Ok(Add::NeedsKey);
        };
        let ending = read_key(path)?;
        let to = free(&|n| numbered(KEYRINGS, ending, n))?;
        line = signed(typed, &to);
        copy = Some((path.to_owned(), to));
    }
    line.push('\n');
    let mut plan = Plan {
        lines: line.clone(),
        key: copy,
        ..Plan::default()
    };
    plan.writes.push(Write {
        path: file,
        old: None,
        new: Some(line),
    });
    Ok(Add::Plan(plan))
}

/// The line with the key in its options.
fn signed(line: &str, key: &str) -> String {
    let (kind, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    match rest.trim_start().strip_prefix('[') {
        Some(options) => format!("{kind} [signed-by={key} {}", options.trim_start()),
        None => format!("{kind} [signed-by={key}] {}", rest.trim_start()),
    }
}
