//! The places that apps and updates come from, through APT's own files.
//!
//! A change is first tried on its own by `save.sh`, which keeps what was there.
use crate::control;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

#[path = "sources/format.rs"]
mod format;
#[path = "sources/mirrors.rs"]
mod mirrors;
#[path = "sources/plan.rs"]
mod plan;
pub use format::Entry;
use format::Format;
pub use mirrors::readable;
#[cfg(test)]
use plan::ppa;
pub use plan::{Add, Plan, add, remove, set_server, set_source_code, set_test_packages, switch};

const SCRIPT: &str = include_str!("sources/save.sh");
/// Trying a source downloads its lists.
const ADMIN_LIMIT: Duration = Duration::from_secs(900);
const LIST: &str = "/etc/apt/sources.list";
const PARTS: &str = "/etc/apt/sources.list.d";
const KEYRINGS: &str = "/etc/apt/keyrings";
/// Files that the distribution writes for its own sources.
const OWN_FILES: [&str; 3] = [
    "official-package-repositories.list",
    "ubuntu.sources",
    "debian.sources",
];
const TEST_PACKAGES: &str = "romeo";

/// The system's folder. A debug build can be pointed at a made-up one, for tests.
pub fn root() -> PathBuf {
    if cfg!(debug_assertions)
        && let Some(root) = std::env::var_os("SHELLWIZ_SOURCES_ROOT")
    {
        return root.into();
    }
    "/".into()
}

/// A path of the system below the root.
fn under(root: &Path, path: &str) -> PathBuf {
    root.join(path.trim_start_matches('/'))
}

pub fn present() -> bool {
    under(&root(), "/usr/bin/apt-get").is_file()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Found,
    /// No key of its own, so the keys for all sources count.
    Shared,
    Missing,
    NotChecked,
}

impl Key {
    pub fn words(self) -> &'static str {
        match self {
            Self::Found => "Signed, key found",
            Self::Shared => "Uses the shared keys",
            Self::Missing => "No key found",
            Self::NotChecked => "Not checked with a key",
        }
    }
}

/// One row of the page: the entries of a file with the same address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub file: String,
    pub ids: Vec<usize>,
    pub name: String,
    pub address: String,
    pub system: bool,
    pub on: bool,
    pub key: Key,
}

/// The servers of the distribution can be changed for one with the same files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Family {
    pub name: &'static str,
    pub current: String,
    suite: String,
    list: &'static str,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Setup {
    pub files: BTreeMap<String, String>,
    pub sources: Vec<Source>,
    /// `None` when there is no source of the system to ask for it.
    pub source_code: Option<bool>,
    pub test_packages: Option<bool>,
    pub families: Vec<Family>,
    pub undo: bool,
    pub ppa: bool,
}

fn host(uri: &str) -> &str {
    let rest = uri.split_once("://").map_or(uri, |(_, rest)| rest);
    let host = rest.split('/').next().unwrap_or_default();
    host.rsplit('@').next().unwrap_or(host)
}

fn official(uri: &str) -> bool {
    let host = host(uri);
    ["ubuntu.com", "linuxmint.com", "debian.org"]
        .iter()
        .any(|own| host == *own || host.ends_with(&format!(".{own}")))
}

fn readable_name(stem: &str) -> String {
    let text = stem.replace(['-', '_', '.'], " ");
    let mut letters = text.trim().chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => "Source".into(),
    }
}

fn name(file: &str, entry: &Entry, system: bool) -> String {
    if let Some(label) = entry.label.as_ref().filter(|label| !label.is_empty()) {
        return label.clone();
    }
    let uri = entry.uris.first().map_or("", String::as_str);
    let suite = entry.suites.first().map_or("", String::as_str);
    if system {
        let security = suite.contains("security");
        let mint = uri.contains("mint") || entry.components.iter().any(|c| c == "upstream");
        return match (mint, uri.contains("debian"), security) {
            (true, ..) => "Linux Mint".into(),
            (_, true, true) => "Debian security updates".into(),
            (_, true, false) => "Debian".into(),
            (_, false, true) => "Ubuntu security updates".into(),
            _ => "Ubuntu".into(),
        };
    }
    if host(uri).starts_with("ppa.launchpad") {
        let mut parts = uri.split('/').skip(3);
        if let (Some(owner), Some(archive)) = (parts.next(), parts.next()) {
            return format!("{} from {owner}", readable_name(archive));
        }
    }
    let stem = file.rsplit('/').next().unwrap_or(file);
    let stem = stem.rsplit_once('.').map_or(stem, |(stem, _)| stem);
    if stem == "sources" || stem == "additional-repositories" {
        readable_name(host(uri))
    } else {
        readable_name(stem)
    }
}

fn key(root: &Path, entry: &Entry, shared: bool) -> Key {
    if entry.trusted {
        Key::NotChecked
    } else if entry.embedded {
        Key::Found
    } else if !entry.signed_by.is_empty() {
        if entry.signed_by.iter().all(|k| under(root, k).is_file()) {
            Key::Found
        } else {
            Key::Missing
        }
    } else if shared {
        Key::Shared
    } else {
        Key::Missing
    }
}

/// The rows of one file. Lines with source code belong to the row of their
/// address, and the switch for source code is for them.
fn rows(root: &Path, file: &str, text: &str, shared: bool) -> Vec<Source> {
    let entries = format::entries(Format::of(file), text);
    let own = file
        .rsplit('/')
        .next()
        .is_some_and(|n| OWN_FILES.contains(&n));
    let mut found: Vec<Source> = Vec::new();
    for entry in &entries {
        let Some(address) = entry.uris.first() else {
            continue;
        };
        if !entry.has("deb") && entries.iter().any(|e| e.has("deb") && e.uris == entry.uris) {
            continue;
        }
        let system = own || official(address);
        let name = name(file, entry, system);
        let same = found
            .iter_mut()
            .find(|s| s.address == *address && s.on == entry.enabled && s.name == name);
        if let Some(source) = same {
            source.ids.push(entry.id);
        } else {
            found.push(Source {
                file: file.to_owned(),
                ids: vec![entry.id],
                name,
                address: address.clone(),
                system,
                on: entry.enabled,
                key: key(root, entry, shared),
            });
        }
    }
    found
}

/// Every entry of the system's own sources, with its file.
fn system_entries(setup: &Setup) -> Vec<(&str, Entry)> {
    let mut found = Vec::new();
    for (file, text) in &setup.files {
        let own = setup.sources.iter().filter(|s| s.system && s.file == *file);
        let addresses: Vec<&str> = own.map(|s| s.address.as_str()).collect();
        for entry in format::entries(Format::of(file), text) {
            if entry.uris.iter().any(|u| addresses.contains(&u.as_str())) {
                found.push((file.as_str(), entry));
            }
        }
    }
    found
}

fn source_code(entries: &[(&str, Entry)]) -> Option<bool> {
    let mut binary = entries
        .iter()
        .filter(|(_, e)| e.enabled && e.has("deb"))
        .peekable();
    binary.peek()?;
    Some(binary.all(|(_, entry)| {
        entry.has("deb-src")
            || entries.iter().any(|(_, other)| {
                other.enabled
                    && other.has("deb-src")
                    && other.uris == entry.uris
                    && other.suites == entry.suites
            })
    }))
}

fn of_mint(entry: &Entry) -> bool {
    entry.components.iter().any(|c| c == "upstream")
}

/// Security updates stay with the distribution's own server.
fn family(entry: &Entry, debian: bool) -> Option<(&'static str, &'static str)> {
    let security = entry.suites.iter().any(|s| s.contains("security"));
    let uri = entry.uris.first()?;
    if security || host(uri).starts_with("security.") {
        None
    } else if of_mint(entry) {
        Some(("Linux Mint", "LinuxMint.mirrors"))
    } else if debian {
        Some(("Debian", "Debian.mirrors"))
    } else {
        Some(("Ubuntu", "Ubuntu.mirrors"))
    }
}

/// Everything that is set up.
pub fn read() -> Result<Setup, String> {
    read_from(&root())
}

fn read_from(root: &Path) -> Result<Setup, String> {
    let unreadable = "The sources could not be read.";
    let mut names = Vec::new();
    if under(root, LIST).is_file() {
        names.push(LIST.to_owned());
    }
    if let Ok(entries) = fs::read_dir(under(root, PARTS)) {
        let mut parts: Vec<_> = entries
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.ends_with(".list") || n.ends_with(".sources"))
            .map(|n| format!("{PARTS}/{n}"))
            .collect();
        parts.sort();
        names.extend(parts);
    }
    let shared = under(root, "/etc/apt/trusted.gpg").is_file()
        || fs::read_dir(under(root, "/etc/apt/trusted.gpg.d"))
            .is_ok_and(|mut keys| keys.next().is_some());
    let mut setup = Setup::default();
    for file in names {
        let Ok(text) = fs::read_to_string(under(root, &file)) else {
            return Err(unreadable.into());
        };
        setup.sources.extend(rows(root, &file, &text, shared));
        setup.files.insert(file, text);
    }
    let release = fs::read_to_string(under(root, "/etc/os-release")).unwrap_or_default();
    let debian = !release.contains("ubuntu") && release.contains("debian");
    let entries = system_entries(&setup);
    let code = source_code(&entries);
    let mint = |(_, e): &&(&str, Entry)| e.enabled && e.has("deb") && of_mint(e);
    let test = entries
        .iter()
        .find(mint)
        .map(|(_, e)| e.components.iter().any(|c| c == TEST_PACKAGES));
    let mut families: Vec<Family> = Vec::new();
    for (_, entry) in entries.iter().filter(|(_, e)| e.enabled && e.has("deb")) {
        if let Some((name, list)) = family(entry, debian)
            && !families.iter().any(|f| f.name == name)
        {
            families.push(Family {
                name,
                list,
                current: entry.uris[0].clone(),
                suite: entry.suites.first().cloned().unwrap_or_default(),
            });
        }
    }
    setup.source_code = code;
    setup.test_packages = test;
    setup.families = families;
    setup.undo = under(root, "/var/backups/shellwiz-sources/files").is_file();
    setup.ppa = under(root, "/usr/bin/add-apt-repository").is_file();
    Ok(setup)
}

/// One plain sentence for what the script or the check said.
fn reason(said: &str) -> String {
    let has = |words: &[&str]| words.iter().any(|word| said.contains(word));
    let sentence = if has(&["did not get permission"]) {
        return said.to_owned();
    } else if has(&["changed just now"]) {
        "Something else changed the sources just now. Nothing was changed."
    } else if has(&[
        "NO_PUBKEY",
        "not signed",
        "EXPKEYSIG",
        "BADSIG",
        "KEYEXPIRED",
    ]) {
        "Nothing changed. The key for this source is missing or is not the right one."
    } else if has(&["does not have a Release", "404 ", "does not support"]) {
        "Nothing changed. The source has nothing for this version of the system."
    } else if has(&[
        "Could not resolve",
        "Could not connect",
        "Unable to connect",
        "Failed to fetch",
        "timed out",
    ]) {
        "Nothing changed. The source could not be reached."
    } else {
        "Nothing changed. The source could not be checked."
    };
    sentence.to_owned()
}

fn run(
    root: &Path,
    arguments: &[String],
    run: impl FnOnce(&[&str]) -> Result<String, String>,
) -> Result<(), String> {
    let base = root.to_string_lossy();
    let mut all = vec!["-c", SCRIPT, "sources", base.trim_end_matches('/')];
    all.extend(arguments.iter().map(String::as_str));
    run(&all).map(drop).map_err(|said| reason(&said))
}

fn as_admin(arguments: &[&str]) -> Result<String, String> {
    let arguments: Vec<_> = ["/bin/sh"].iter().chain(arguments).copied().collect();
    control::run_with("pkexec", &arguments, None, ADMIN_LIMIT)
}

fn arguments(plan: &Plan) -> Vec<String> {
    let (key, to) = match &plan.key {
        Some((from, to)) => (from.to_string_lossy().into_owned(), to.clone()),
        None => Default::default(),
    };
    let mut all = vec![
        "save".into(),
        plan.lines.clone(),
        plan.blocks.clone(),
        key,
        to,
    ];
    let has = |text: &Option<String>| if text.is_some() { "yes" } else { "no" }.to_owned();
    for write in &plan.writes {
        all.extend([
            write.path.clone(),
            has(&write.old),
            write.old.clone().unwrap_or_default(),
            has(&write.new),
            write.new.clone().unwrap_or_default(),
        ]);
    }
    all
}

pub fn save(plan: &Plan) -> Result<(), String> {
    run(&root(), &arguments(plan), as_admin)
}

pub fn add_ppa(name: &str) -> Result<(), String> {
    run(&root(), &["ppa".into(), name.into()], as_admin)
}

pub fn undo() -> Result<(), String> {
    run(&root(), &["undo".into()], as_admin)
}

/// The countries to look in first: that of the time zone, then of the language.
fn countries(root: &Path) -> Vec<String> {
    let zone = fs::read_link(under(root, "/etc/localtime")).ok();
    let zone = zone.as_deref().and_then(Path::to_str);
    let zone = zone.and_then(|path| path.split_once("zoneinfo/"));
    let table = fs::read_to_string(under(root, "/usr/share/zoneinfo/zone1970.tab"));
    let mut found: Vec<String> = zone
        .zip(table.ok())
        .and_then(|((_, zone), table)| mirrors::zone_country(&table, zone))
        .into_iter()
        .collect();
    let locale = ["LC_ALL", "LC_TIME", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find_map(|value| mirrors::locale_country(&value));
    found.extend(locale);
    found.dedup();
    found
}

/// The five fastest servers for one family, with their speed.
pub fn fastest(family: &Family) -> Result<Vec<(String, f64)>, String> {
    let root = root();
    let path = format!("/usr/share/python-apt/templates/{}", family.list);
    let text = fs::read_to_string(under(&root, &path))
        .map_err(|_| "This computer has no list of other servers.".to_owned())?;
    let urls = mirrors::choose(&mirrors::parse(&text), &countries(&root), &family.current);
    mirrors::measure(&urls, &family.suite)
}

#[cfg(test)]
#[path = "sources/tests.rs"]
mod tests;
