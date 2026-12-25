//! The keyboard layouts the desktop keeps in its settings.
use crate::{
    control::{self, Desktop},
    pages::keep::{self, Undo},
};

/// Cinnamon reads this script itself, so it says which settings it listens to.
const CINNAMON_KEYBOARD: &str = "/usr/share/cinnamon/js/ui/keyboardManager.js";
const RULES: &str = "/usr/share/X11/xkb/rules/evdev.lst";
/// An X keyboard holds four groups, and Cinnamon's own settings stop there.
const CINNAMON_MOST: usize = 4;
/// The switching combinations Cinnamon's own settings offer as working.
const SWITCH_OPTIONS: [&str; 12] = [
    "grp:alt_shift_toggle",
    "grp:ctrl_shift_toggle",
    "grp:shifts_toggle",
    "grp:caps_toggle",
    "grp:shift_caps_toggle",
    "grp:alt_caps_toggle",
    "grp:ctrl_alt_toggle",
    "grp:toggle",
    "grp:rctrl_toggle",
    "grp:menu_toggle",
    "grp:sclk_toggle",
    "grp:ctrl_space_toggle",
];
/// The rules list these as one choice. The other groups may have several.
const ONE_ONLY: [&str; 6] = ["caps", "altwin", "keypad", "kpdl", "nbsp", "esperanto"];
/// Shown first, because people look for them.
const COMMON: [&str; 5] = ["caps", "Compose key", "ctrl", "altwin", "lv3"];
/// Draws the keys of a layout in a window of its own.
const PREVIEW: &str = "/usr/bin/gkbd-keyboard-display";
const NOT_HERE: &str = "This desktop keeps its keyboard layouts where these settings cannot reach.";

/// One entry of the list. `kind` is `xkb` for a layout, otherwise an input method.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub kind: String,
    pub id: String,
}

impl Source {
    pub fn layout(id: &str) -> Self {
        Self {
            kind: "xkb".into(),
            id: id.into(),
        }
    }
}

/// Extra keyboard options that belong together, such as Caps Lock behavior.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub code: String,
    pub title: String,
    pub options: Vec<(String, String)>,
    pub one_only: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names {
    pub groups: Vec<Group>,
    /// Ids such as `se` and `se+nodeadkeys` with their names.
    pub layouts: Vec<(String, String)>,
    /// Switching combinations that may be offered, with their names.
    pub switches: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub sources: Vec<Source>,
    /// The desktop's own shortcuts for the next layout, such as `<Super>space`.
    pub shortcuts: Vec<String>,
    /// Extra switching combinations now in the keyboard options.
    pub switches: Vec<String>,
    /// Every extra keyboard option now set.
    pub options: Vec<String>,
    /// Whether each window keeps its own layout, when the desktop can.
    pub per_window: Option<bool>,
    /// The keys of a layout can be shown.
    pub preview: bool,
    /// How many entries the desktop can hold.
    pub most: Option<usize>,
    /// A new combination only starts to work at the next sign-in.
    pub switch_waits: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Add(Source),
    Remove(Source),
    /// One step towards the start of the list, or towards its end.
    Move(Source, bool),
    Switch(Option<String>),
    /// Takes these options away, then sets one, given with its group.
    Options {
        drop: Vec<String>,
        add: Option<(String, String)>,
    },
    PerWindow(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Store {
    Cinnamon,
    Gnome,
    /// Cinnamon before it moved to input sources.
    Old,
}

impl Store {
    fn schema(self) -> &'static str {
        match self {
            Self::Cinnamon => "org.cinnamon.desktop.input-sources",
            Self::Gnome => "org.gnome.desktop.input-sources",
            Self::Old => "org.gnome.libgnomekbd.keyboard",
        }
    }

    /// The key of the list and the key of the keyboard options.
    fn keys(self) -> (&'static str, &'static str) {
        match self {
            Self::Old => ("layouts", "options"),
            _ => ("sources", "xkb-options"),
        }
    }

    fn shortcuts(self) -> Option<&'static str> {
        match self {
            Self::Cinnamon => Some("org.cinnamon.desktop.keybindings.wm"),
            Self::Gnome => Some("org.gnome.desktop.wm.keybindings"),
            Self::Old => None,
        }
    }
}

/// `script` is Cinnamon's keyboard code, when it can be read.
fn cinnamon_store(script: Option<&str>) -> Store {
    if script.is_none_or(|text| text.contains("org.cinnamon.desktop.input-sources")) {
        Store::Cinnamon
    } else {
        Store::Old
    }
}

fn store() -> Result<Store, String> {
    let store = match control::desktop() {
        Desktop::Cinnamon => {
            cinnamon_store(std::fs::read_to_string(CINNAMON_KEYBOARD).ok().as_deref())
        }
        Desktop::Gnome => Store::Gnome,
        _ => return Err(NOT_HERE.into()),
    };
    let (list, options) = store.keys();
    if control::has_key(store.schema(), list) && control::has_key(store.schema(), options) {
        Ok(store)
    } else {
        Err(NOT_HERE.into())
    }
}

/// The text `gsettings` prints for a list, such as `['a', 'b']` or `@as []`.
struct Text<'a>(std::iter::Peekable<std::str::Chars<'a>>);

impl<'a> Text<'a> {
    fn new(text: &'a str) -> Self {
        let text = text.trim();
        // An empty list carries its type.
        let text = match text.strip_prefix('@') {
            Some(rest) => rest.split_once(' ').map_or("", |(_, value)| value),
            None => text,
        };
        Self(text.chars().peekable())
    }

    fn take(&mut self, wanted: char) -> bool {
        while self.0.next_if(|c| c.is_whitespace()).is_some() {}
        self.0.next_if_eq(&wanted).is_some()
    }

    fn string(&mut self) -> Option<String> {
        while self.0.next_if(|c| c.is_whitespace()).is_some() {}
        let quote = self.0.next_if(|c| matches!(c, '\'' | '"'))?;
        let mut out = String::new();
        loop {
            match self.0.next()? {
                c if c == quote => return Some(out),
                '\\' => out.push(match self.0.next()? {
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    'a' => '\x07',
                    'b' => '\x08',
                    'f' => '\x0c',
                    'v' => '\x0b',
                    'u' => self.code(4)?,
                    'U' => self.code(8)?,
                    other => other,
                }),
                other => out.push(other),
            }
        }
    }

    fn code(&mut self, digits: usize) -> Option<char> {
        let mut value = 0;
        for _ in 0..digits {
            value = value * 16 + self.0.next()?.to_digit(16)?;
        }
        char::from_u32(value)
    }

    /// Nothing may follow the closing bracket.
    fn list<T>(mut self, mut item: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let mut items = Vec::new();
        if !self.take('[') {
            return None;
        }
        if !self.take(']') {
            loop {
                items.push(item(&mut self)?);
                if self.take(']') {
                    break;
                }
                if !self.take(',') {
                    return None;
                }
            }
        }
        self.0.next().is_none().then_some(items)
    }
}

fn parse_strings(text: &str) -> Option<Vec<String>> {
    Text::new(text).list(Text::string)
}

fn parse_pairs(text: &str) -> Option<Vec<Source>> {
    Text::new(text).list(|text| {
        if !text.take('(') {
            return None;
        }
        let kind = text.string()?;
        if !text.take(',') {
            return None;
        }
        let id = text.string()?;
        text.take(')').then_some(Source { kind, id })
    })
}

fn quote(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars() {
        match c {
            '\'' | '\\' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

fn write_list(items: Vec<String>, kind: &str) -> String {
    if items.is_empty() {
        format!("@{kind} []")
    } else {
        format!("[{}]", items.join(", "))
    }
}

fn write_strings(items: &[String]) -> String {
    write_list(items.iter().map(|item| quote(item)).collect(), "as")
}

fn write_pairs(sources: &[Source]) -> String {
    let pairs = sources
        .iter()
        .map(|source| format!("({}, {})", quote(&source.kind), quote(&source.id)));
    write_list(pairs.collect(), "a(ss)")
}

/// The old settings write `se\tnodeadkeys` where the new ones write `se+nodeadkeys`.
fn parse_sources(store: Store, text: &str) -> Option<Vec<Source>> {
    if store != Store::Old {
        return parse_pairs(text);
    }
    let layouts = parse_strings(text)?;
    Some(
        layouts
            .iter()
            .map(|layout| Source::layout(&layout.replacen('\t', "+", 1)))
            .collect(),
    )
}

fn write_sources(store: Store, sources: &[Source]) -> String {
    if store != Store::Old {
        return write_pairs(sources);
    }
    let layouts: Vec<_> = sources
        .iter()
        .map(|source| source.id.replacen('+', "\t", 1))
        .collect();
    write_strings(&layouts)
}

/// The switching combination of an option. The old settings put `grp\t` before it.
fn switch_of(option: &str) -> Option<&str> {
    let option = option.rsplit('\t').next().unwrap_or(option);
    option.starts_with("grp:").then_some(option)
}

/// Replaces the switching combinations and keeps every other option.
fn with_switch(store: Store, options: &[String], switch: Option<&str>) -> Vec<String> {
    let mut kept: Vec<_> = options
        .iter()
        .filter(|option| switch_of(option).is_none())
        .cloned()
        .collect();
    if let Some(switch) = switch {
        kept.push(match store {
            Store::Old => format!("grp\t{switch}"),
            _ => switch.to_owned(),
        });
    }
    kept
}

/// The option itself. The old settings write its group and a tab before it.
fn plain(option: &str) -> &str {
    option.rsplit('\t').next().unwrap_or(option)
}

/// Changes the named options and keeps every other one.
fn with_options(
    store: Store,
    options: &[String],
    drop: &[String],
    add: Option<&(String, String)>,
) -> Vec<String> {
    let mut kept: Vec<_> = options
        .iter()
        .filter(|option| !drop.iter().any(|gone| gone == plain(option)))
        .cloned()
        .collect();
    if let Some((group, option)) = add {
        kept.push(match store {
            Store::Old => format!("{group}\t{option}"),
            _ => option.clone(),
        });
    }
    kept
}

/// The list after a change, or why it may not be made.
fn apply(sources: &[Source], change: &Change, most: Option<usize>) -> Result<Vec<Source>, String> {
    let mut sources = sources.to_vec();
    let place = |sources: &[Source], source| {
        sources
            .iter()
            .position(|other| other == source)
            .ok_or("The list changed in the meantime. Try again.")
    };
    match change {
        Change::Add(source) => {
            if most.is_some_and(|most| sources.len() >= most) {
                return Err("The list is full. Remove a layout first.".into());
            }
            if !sources.contains(source) {
                sources.push(source.clone());
            }
        }
        Change::Remove(source) => {
            let index = place(&sources, source)?;
            sources.remove(index);
            if !sources.iter().any(|other| other.kind == "xkb") {
                return Err("The last keyboard layout stays.".into());
            }
        }
        Change::Move(source, earlier) => {
            let index = place(&sources, source)?;
            let other = if *earlier {
                index.checked_sub(1)
            } else {
                Some(index + 1)
            };
            if let Some(other) = other.filter(|&other| other < sources.len()) {
                sources.swap(index, other);
            }
        }
        Change::Switch(_) | Change::Options { .. } | Change::PerWindow(_) => {}
    }
    Ok(sources)
}

fn unreadable() -> String {
    "The keyboard settings could not be read.".into()
}

fn read_sources(store: Store) -> Result<Vec<Source>, String> {
    let text = control::get(store.schema(), store.keys().0).map_err(|_| unreadable())?;
    parse_sources(store, &text).ok_or_else(unreadable)
}

fn read_options(store: Store) -> Result<Vec<String>, String> {
    let text = control::get(store.schema(), store.keys().1).map_err(|_| unreadable())?;
    parse_strings(&text).ok_or_else(unreadable)
}

pub fn read() -> Result<Status, String> {
    let store = store()?;
    let shortcuts = store
        .shortcuts()
        .filter(|schema| control::has_key(schema, "switch-input-source"))
        .and_then(|schema| control::get(schema, "switch-input-source").ok())
        .and_then(|text| parse_strings(&text))
        .unwrap_or_default();
    let options = read_options(store)?;
    let per_window = per_window_key(store)
        .and_then(|(schema, key)| control::get(schema, key).ok())
        .map(|value| value == "true");
    Ok(Status {
        preview: std::path::Path::new(PREVIEW).exists(),
        per_window,
        sources: read_sources(store)?,
        shortcuts,
        switches: options
            .iter()
            .filter_map(|option| switch_of(option))
            .map(str::to_owned)
            .collect(),
        options: options.iter().map(|o| plain(o).to_owned()).collect(),
        most: (store != Store::Gnome).then_some(CINNAMON_MOST),
        switch_waits: store == Store::Cinnamon && !control::wayland(),
    })
}

fn per_window_key(store: Store) -> Option<(&'static str, &'static str)> {
    let (schema, key) = match store {
        Store::Old => ("org.gnome.libgnomekbd.desktop", "group-per-window"),
        _ => (store.schema(), "per-window"),
    };
    control::has_key(schema, key).then_some((schema, key))
}

/// Opens the window with the keys and does not wait for it to close.
pub fn show_keys(layout: &str) -> Result<(), String> {
    // The tool writes a variant after a tab.
    let layout = layout.replacen('+', "\t", 1);
    let mut child = std::process::Command::new("gkbd-keyboard-display")
        .args(["-l", &layout])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|_| "The keys could not be shown.".to_owned())?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Whether a change takes away the layout that is in use, which is the first.
fn turns_off(sources: &[Source], change: &Change) -> bool {
    matches!(change, Change::Remove(source) if sources.first() == Some(source))
}

/// Reads again first, so a change made elsewhere is not undone.
pub fn change(change: &Change) -> Result<(), String> {
    let store = store()?;
    let (list, options) = store.keys();
    let mut before = None;
    let (schema, key, value) = match change {
        Change::PerWindow(on) => {
            let (schema, key) = per_window_key(store).ok_or(NOT_HERE)?;
            (schema, key, on.to_string())
        }
        Change::Switch(switch) => {
            let kept = with_switch(store, &read_options(store)?, switch.as_deref());
            (store.schema(), options, write_strings(&kept))
        }
        Change::Options { drop, add } => {
            let kept = with_options(store, &read_options(store)?, drop, add.as_ref());
            (store.schema(), options, write_strings(&kept))
        }
        _ => {
            let most = (store != Store::Gnome).then_some(CINNAMON_MOST);
            let old = read_sources(store)?;
            let sources = apply(&old, change, most)?;
            if turns_off(&old, change) {
                before = Some(control::get(store.schema(), list).map_err(|_| unreadable())?);
            }
            (store.schema(), list, write_sources(store, &sources))
        }
    };
    control::set(schema, key, &value)
        .map_err(|_| "The desktop did not accept the change.".to_owned())?;
    if let Some(before) = before {
        keep::start(Undo::new(
            "keyboard layout",
            "The old keyboard layout could not be put back.",
            move || control::set(schema, key, &before),
        ));
    }
    Ok(())
}

/// Reads the sections of the `.lst` file of the keyboard rules.
fn parse_rules(text: &str) -> Names {
    let mut names = Names::default();
    let mut section = "";
    let mut switches = Vec::new();
    for line in text.lines() {
        if let Some(title) = line.strip_prefix('!') {
            section = title.trim();
            continue;
        }
        let Some((code, name)) = line.trim().split_once(char::is_whitespace) else {
            continue;
        };
        let name = name.trim();
        match section {
            "layout" if code != "custom" => names.layouts.push((code.into(), name.into())),
            "variant" => {
                if let Some((layout, name)) = name.split_once(": ") {
                    names
                        .layouts
                        .push((format!("{layout}+{code}"), name.into()));
                }
            }
            // A group's own line has no colon. One group has a space in its name.
            "option" if !code.contains(':') || code.ends_with(':') => {
                if let Some((code, title)) = line.trim().split_once("  ") {
                    names.groups.push(Group {
                        code: code.into(),
                        title: title.trim().into(),
                        options: Vec::new(),
                        one_only: ONE_ONLY.contains(&code),
                    });
                }
            }
            "option" => {
                switches.push((code.to_owned(), name.to_owned()));
                if let Some(group) = names.groups.last_mut() {
                    group.options.push((code.into(), name.into()));
                }
            }
            _ => {}
        }
    }
    names.switches = SWITCH_OPTIONS
        .iter()
        .filter_map(|wanted| switches.iter().find(|(code, _)| code == wanted).cloned())
        .collect();
    // Switching has its own control, and `custom` is for people's own files.
    names
        .groups
        .retain(|g| g.code != "grp" && g.code != "custom" && !g.options.is_empty());
    names.groups.sort_by_key(|group| {
        COMMON
            .iter()
            .position(|code| *code == group.code)
            .unwrap_or(COMMON.len())
    });
    names
}

pub fn names() -> Names {
    std::fs::read_to_string(RULES)
        .map(|text| parse_rules(&text))
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "layouts/tests.rs"]
mod tests;
