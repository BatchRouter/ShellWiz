//! Keeps the help pages and the table of systems in step with the program.
use shellwiz::keywiz;
use std::{
    collections::{BTreeSet, HashSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: impl AsRef<Path>) -> String {
    let path = root().join(path);
    let text = fs::read_to_string(&path);
    let text = text.unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    // A checkout on Windows may end its lines in two bytes.
    text.replace("\r\n", "\n")
}

/// The help pages, by name, with their text.
fn pages() -> Vec<(String, String)> {
    let folder = root().join("docs/help");
    let mut found: Vec<_> = fs::read_dir(folder)
        .expect("docs/help")
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|end| end == "md"))
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            (name, read(entry.path()))
        })
        .collect();
    found.sort();
    found
}

/// What stands between `open` and `close`, everywhere in the text.
fn between<'a>(text: &'a str, open: &str, close: char) -> impl Iterator<Item = &'a str> {
    text.split(open)
        .skip(1)
        .filter_map(move |rest| rest.split_once(close).map(|(inside, _)| inside))
}

#[test]
fn every_link_and_picture_is_there() {
    let mut shown = HashSet::new();
    for (name, text) in pages() {
        for target in between(&text, "](", ')') {
            if target.starts_with("https://") {
                continue;
            }
            let file = root().join("docs/help").join(target);
            assert!(file.is_file(), "{name} links to {target}");
            shown.insert(file);
        }
    }
    let mut total = 0;
    for entry in fs::read_dir(root().join("docs/help/pictures")).expect("pictures") {
        let entry = entry.expect("a picture");
        let size = entry.metadata().expect("its size").len();
        let path = entry.path();
        assert!(shown.contains(&path), "no page shows {}", path.display());
        assert!(size < 150 * 1024, "{} has {size} bytes", path.display());
        total += size;
    }
    assert!(total < 4 * 1024 * 1024, "the pictures have {total} bytes");
    // The shared build removes the website before it tests, so it can be gone.
    if root().join("docs/index.html").is_file() {
        assert!(
            read("docs/index.html").contains("/docs/help"),
            "the website"
        );
    }
}

/// The titles of the settings pages, read from the list and the files of the pages.
fn page_titles() -> Vec<String> {
    let list = read("src/pages.rs");
    let list = list.split_once("pages! {\n    \"\"").expect("the list").1;
    let list = list.split_once("\n}").expect("the end of the list").0;
    let modules = list
        .split(['[', ']', ',', '\n'])
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .filter(|word| word.chars().all(|c| c.is_ascii_lowercase() || c == '_'));
    let mut titles = Vec::new();
    for module in modules {
        // Include platform-only pages even when checking help on another system.
        let path = ["src/pages", "src/windows/pages", "src/linux/pages"]
            .map(|dir| root().join(dir).join(format!("{module}.rs")))
            .into_iter()
            .find(|path| path.is_file())
            .expect(module);
        let text = read(path);
        let page = text.split_once("PAGE: super::Page").expect(module).1;
        let title = page.split_once("title:").expect(module).1;
        let title = title.split_once("words:").expect(module).0;
        let found = title.split('"').skip(1).step_by(2);
        titles.extend(found.map(str::to_owned));
    }
    titles
}

#[test]
fn every_settings_page_is_named() {
    let help = read("docs/help/settings.md");
    let titles = page_titles();
    assert!(titles.len() > 40, "only {} pages were found", titles.len());
    for title in titles {
        assert!(help.contains(&format!("**{title}**")), "{title} is missing");
    }
}

/// `<Super><Shift>r` as `Super+Shift+R`.
fn spelled(keys: &str) -> String {
    let mut rest = keys;
    let mut parts = Vec::new();
    while let Some((held, after)) = rest.strip_prefix('<').and_then(|r| r.split_once('>')) {
        parts.push(held.to_owned());
        rest = after;
    }
    parts.push(match rest {
        "period" => ".".to_owned(),
        "semicolon" => ";".to_owned(),
        key if key.len() == 1 => key.to_uppercase(),
        key => key.to_owned(),
    });
    parts.join("+")
}

/// Keys that no table holds: each with the file and the words that listen to it.
/// A file that starts with `filewiz:` belongs to the file window's crate.
#[rustfmt::skip]
const HEARD: &[(&str, &str, &str)] = &[
    ("Super", "src/linux/hotkeys.rs", "const SUPER: [u32; 2]"),
    ("Super+1", "src/linux/hotkeys.rs", "const NUMBERS: [u32; 10]"),
    ("Alt", "window-manager/src/input.rs", "held.alt"),
    ("Tab", "src/surfaces/switcher.rs", "Key::Tab"),
    ("Alt+Tab", "window-manager/src/input.rs", "tab && held.alt && !held.logo"),
    ("Alt+Shift+Tab", "window-manager/src/input.rs", "Step::Previous"),
    ("Alt+`", "window-manager/src/input.rs", "KEY_grave if held.alt"),
    ("Super+Tab", "window-manager/src/input.rs", "tab && held.logo && !held.alt"),
    ("Q", "window-manager/src/input.rs", "keysyms::KEY_q"),
    ("Alt+F4", "window-manager/src/input.rs", "held.alt && key == keysyms::KEY_F4"),
    ("Alt+Space", "window-manager/src/input.rs", "held.alt && plain == Some(keysyms::KEY_space)"),
    ("Ctrl+Alt+F11", "src/signin.rs", "press Ctrl+Alt+F11 to return"),
    ("Shift+F10", "src/surfaces/search.rs", "Modifiers::SHIFT, Key::F10"),
    ("Enter", "src/surfaces/search.rs", "Modifiers::NONE, Key::Enter"),
    ("Ctrl+Enter", "src/surfaces/search.rs", "Modifiers::CTRL, Key::Enter"),
    ("Up", "src/surfaces/search.rs", "Key::ArrowUp"),
    ("Down", "src/surfaces/search.rs", "Key::ArrowDown"),
    ("Right", "src/surfaces/search.rs", "Key::ArrowRight"),
    ("Ctrl+Tab", "src/surfaces/search_filters.rs", "Modifiers::CTRL, Key::Tab"),
    ("Escape", "src/app/draw.rs", "egui::Key::Escape"),
    ("Ctrl+F", "src/desktop/settings_window.rs", "Ctrl+F   Search settings"),
    ("Ctrl+A", "src/desktop_icons/input.rs", "Modifiers::COMMAND, Key::A"),
    ("Ctrl+C", "src/desktop_icons/input.rs", "ClipboardKey::Copy"),
    ("Ctrl+X", "src/desktop_icons/input.rs", "ClipboardKey::Cut"),
    ("Ctrl+V", "src/desktop_icons/input.rs", "ClipboardKey::Paste"),
    ("F2", "src/desktop_icons/input.rs", "Key::F2"),
    ("Delete", "src/desktop_icons/input.rs", "Key::Delete"),
    ("Ctrl+Right", "src/desktop_icons/input.rs", "Modifiers::COMMAND, *key"),
    ("A", "src/shots/pick.rs", "(Key::A, Kind::Area)"),
    ("W", "src/shots/pick.rs", "(Key::W, Kind::Window)"),
    ("S", "src/shots/pick.rs", "(Key::S, Kind::Screen)"),
    ("P", "src/shots/pick.rs", "none, Key::P"),
    ("D", "src/shots/pick.rs", "none, Key::D"),
    ("L", "src/shots/pick.rs", "none, Key::L"),
    ("V", "src/shots/pick.rs", "none, Key::V"),
    ("O", "src/shots/pick.rs", "none, Key::O"),
    ("M", "src/shots/pick.rs", "none, Key::M"),
    ("K", "src/shots/edit.rs", "Modifiers::NONE, Key::K"),
    ("R", "src/shots/edit.rs", "Modifiers::NONE, Key::R"),
    ("Ctrl+Z", "src/shots/edit.rs", "Modifiers::COMMAND, Key::Z"),
    ("Ctrl+S", "src/shots/edit.rs", "Modifiers::COMMAND, Key::S"),
    ("Ctrl+Shift+S", "src/shots/edit.rs", "Modifiers::COMMAND | Modifiers::SHIFT, Key::S"),
    ("Space", "filewiz:src/files.rs", "Modifiers::NONE, Key::Space"),
    ("Alt+Up", "filewiz:src/files.rs", "Modifiers::ALT, Key::ArrowUp"),
    ("Alt+Left", "filewiz:src/files.rs", "Modifiers::ALT, Key::ArrowLeft"),
    ("Alt+P", "filewiz:src/files.rs", "Modifiers::ALT, Key::P"),
    ("Alt+Enter", "filewiz:src/files.rs", "Modifiers::ALT, Key::Enter"),
    ("Ctrl+L", "filewiz:src/files.rs", "Modifiers::CTRL, Key::L"),
    ("Ctrl+T", "filewiz:src/files.rs", "Modifiers::CTRL, Key::T"),
    ("Ctrl+Shift+N", "filewiz:src/files.rs", "Modifiers::CTRL | Modifiers::SHIFT, Key::N"),
    ("F5", "filewiz:src/files.rs", "Modifiers::NONE, Key::F5"),
];

/// Where Cargo keeps the source of the file window.
fn filewiz() -> PathBuf {
    let out = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--locked"])
        .current_dir(root())
        .output()
        .expect("cargo metadata");
    let all: serde_json::Value = serde_json::from_slice(&out.stdout).expect("its answer");
    let packages = all["packages"].as_array().expect("packages");
    let package = packages.iter().find(|package| package["name"] == "filewiz");
    let manifest = package.and_then(|package| package["manifest_path"].as_str());
    let manifest = Path::new(manifest.expect("filewiz"));
    manifest.parent().expect("its folder").to_owned()
}

/// Every key the program listens to, as the help writes it.
fn known_keys() -> BTreeSet<String> {
    let mut known: BTreeSet<String> = keywiz::Action::ALL
        .into_iter()
        .map(|action| action.default_shortcut().label().replace(' ', ""))
        .collect();
    let session = read("src/linux/session_keys.rs");
    let table = session.split_once("fn built_in()").expect("the table").1;
    let table = table.split_once("fn wanted()").expect("its end").0;
    known.extend(between(table, "(\"", '"').map(spelled));
    let filewiz = filewiz();
    for &(keys, file, words) in HEARD {
        let text = match file.strip_prefix("filewiz:") {
            Some(file) => read(filewiz.join(file)),
            None => read(file),
        };
        assert!(text.contains(words), "{file} no longer listens to {keys}");
        known.insert(keys.to_owned());
    }
    known
}

#[test]
fn every_named_key_is_one_the_program_uses() {
    let known = known_keys();
    let mut named = 0;
    for (name, text) in pages() {
        for keys in between(&text, "<kbd>", '<') {
            assert!(known.contains(keys), "{name} names {keys}");
            named += 1;
        }
    }
    assert!(named > 50, "only {named} keys were found");
}

/// The numbers of the items in a document with one table row for each.
fn numbers(text: &str) -> BTreeSet<String> {
    let cells = text.lines().filter_map(|line| line.strip_prefix("| "));
    let first = cells.filter_map(|line| line.split_once(" |").map(|(cell, _)| cell));
    first
        .flat_map(|cell| cell.split(", "))
        .filter(|cell| {
            let mut parts = cell.splitn(2, '-');
            let letters = parts.next().is_some_and(|part| part.len() == 1);
            letters && parts.next().is_some_and(|part| part.parse::<u32>().is_ok())
        })
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_table_of_systems_has_every_item() {
    let table = read("docs/systems.md");
    assert_eq!(numbers(&read("docs/roadmap.md")), numbers(&table));
    let rows = table.lines().filter(|line| !numbers(line).is_empty());
    for row in rows {
        let cells: Vec<_> = row.split('|').map(str::trim).collect();
        assert_eq!(cells.len(), 8, "{row}");
        for state in &cells[3..7] {
            let partly = state
                .strip_prefix("partly (")
                .and_then(|rest| rest.strip_suffix(')'))
                .is_some_and(|why| why.split_whitespace().count() == 3);
            let plain = ["yes", "no", "does not apply", "not known"].contains(state);
            assert!(plain || partly, "{row}: {state}");
        }
    }
}
