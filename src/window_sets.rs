//! Windows that come back to their places: rules for the windows of one app,
//! and sets of windows that were saved together.
use crate::{
    catalog::{Entry, Kind},
    layouts::{self, Bounds, Command, Manner},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// The rows about it in the menus of a window.
pub const KEEP: &str = "Always open like this";
pub const FORGET: &str = "Forget how it opens";

/// An app that needs longer than this to open a window is not waited for.
const LONGEST: Duration = Duration::from_secs(60);
/// A window this close to a part of the screen fills it.
const CLOSE: i32 = 3;

/// How all windows of an app open.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    /// What the windows of the app are known by.
    pub app: String,
    /// What people call it.
    pub name: String,
    pub manner: Manner,
}

/// A window of a set.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Member {
    pub app: String,
    pub name: String,
    /// What starts the app.
    pub start: Option<PathBuf>,
    pub manner: Manner,
}

impl Member {
    pub fn entry(&self) -> Option<Entry> {
        Some(Entry {
            label: self.name.clone(),
            path: self.start.clone()?,
            kind: Kind::App,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Set {
    pub name: String,
    /// From the lowest to the one on top.
    pub windows: Vec<Member>,
}

impl Set {
    /// The apps in it, each once, in the words of a list.
    pub fn apps(&self) -> String {
        let mut names: Vec<&str> = Vec::new();
        for window in &self.windows {
            if !names.contains(&window.name.as_str()) {
                names.push(&window.name);
            }
        }
        names.join(", ")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub rules: Vec<Rule>,
    pub sets: Vec<Set>,
}

/// What somebody can ask for.
#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    /// Saves the open windows, with this name or with a new one.
    Save(Option<String>),
    Open(String),
    Remove(String),
    /// New windows of this one's app open like it.
    Keep(isize, u32),
    /// Windows of this app open as usual again.
    Forget(String),
}

/// One change.
#[derive(Clone, Debug)]
pub enum Change {
    /// A rule takes the place of an older one for the same app.
    Rule(Rule),
    Forget(String),
    /// So does a set with the same name.
    Set(Set),
    Remove(String),
}

impl Saved {
    fn change(&mut self, change: &Change) {
        match change {
            Change::Rule(rule) => match self.rules.iter_mut().find(|old| old.app == rule.app) {
                Some(old) => old.clone_from(rule),
                None => self.rules.push(rule.clone()),
            },
            Change::Forget(app) => self.rules.retain(|rule| rule.app != *app),
            Change::Set(set) => match self.sets.iter_mut().find(|old| old.name == set.name) {
                Some(old) => old.clone_from(set),
                None => self.sets.push(set.clone()),
            },
            Change::Remove(name) => self.sets.retain(|set| set.name != *name),
        }
    }

    pub fn rule(&self, app: &str) -> Option<&Rule> {
        self.rules.iter().find(|rule| rule.app == app)
    }

    pub fn set(&self, name: &str) -> Option<&Set> {
        self.sets.iter().find(|set| set.name == name)
    }

    /// A name for a set with these apps that no other set has.
    pub fn name_for(&self, set: &Set) -> String {
        let apps = set.apps();
        let apps: Vec<_> = apps.split(", ").collect();
        let name = match apps.as_slice() {
            [one] => (*one).to_owned(),
            [one, two] => format!("{one} and {two}"),
            [one, two, rest @ ..] => format!("{one}, {two} and {} more", rest.len()),
            [] => String::new(),
        };
        let free = |name: &String| self.set(name).is_none();
        let numbered = (2..).map(|number| format!("{name} {number}"));
        let mut names = std::iter::once(name.clone()).chain(numbered);
        names.find(free).unwrap_or(name)
    }
}

static SAVED: Mutex<Option<Arc<Saved>>> = Mutex::new(None);
static WRITING: Mutex<()> = Mutex::new(());

fn file() -> Option<PathBuf> {
    // Tests must not touch the file of whoever runs them.
    if cfg!(test) {
        return None;
    }
    shellwiz::settings_dir().map(|folder| folder.join("window-sets.json"))
}

fn load(path: &Path) -> Saved {
    let bytes = fs::read(path).unwrap_or_default();
    serde_json::from_slice(&bytes).unwrap_or_default()
}

/// Everything that is saved. Only the first call reads the file.
pub fn saved() -> Arc<Saved> {
    let Ok(mut known) = SAVED.lock() else {
        return Arc::default();
    };
    let read = || Arc::new(file().map(|path| load(&path)).unwrap_or_default());
    known.get_or_insert_with(read).clone()
}

/// Shows the change at once and then saves it.
pub fn apply(change: &Change) -> Result<(), String> {
    let mut all = (*saved()).clone();
    all.change(change);
    if let Ok(mut known) = SAVED.lock() {
        *known = Some(Arc::new(all));
    }
    let Some(path) = file() else { return Ok(()) };
    let _one = WRITING.lock();
    // Another program of ours may have changed other things meanwhile.
    let mut all = load(&path);
    all.change(change);
    crate::learned::store(&path, &all)
        .map_err(|error| format!("The change could not be saved. {error}."))?;
    if let Ok(mut known) = SAVED.lock() {
        *known = Some(Arc::new(all));
    }
    Ok(())
}

/// The part of the screen that a window fills.
pub fn part(area: Bounds, free: Bounds) -> Option<Command> {
    let near = |zone: Bounds| {
        let mut sides = zone.iter().zip(area);
        sides.all(|(side, own)| (side - own).abs() <= CLOSE)
    };
    let parts = layouts::OPTIONS.iter().map(|(command, _)| *command);
    parts
        .filter(|command| !matches!(command, Command::Maximize | Command::Restore))
        .find(|command| layouts::zone(*command, free).is_some_and(near))
}

/// The displays with their names.
pub fn screens() -> Vec<(String, Bounds)> {
    let all = crate::displays::all().unwrap_or_default().into_iter();
    all.map(|display| {
        let area = display.bounds;
        (
            display.device,
            [area.left, area.top, area.right, area.bottom],
        )
    })
    .collect()
}

/// The display with the middle of this area.
fn screen_of(area: Bounds, screens: &[(String, Bounds)]) -> Option<&(String, Bounds)> {
    let (x, y) = ((area[0] + area[2]) / 2, (area[1] + area[3]) / 2);
    let within = |[left, top, right, bottom]: Bounds| {
        (left..right).contains(&x) && (top..bottom).contains(&y)
    };
    screens.iter().find(|(_, bounds)| within(*bounds))
}

/// How a window that has this place opens again. `free` is its display without
/// the bars.
pub fn manner(area: Bounds, free: Option<Bounds>, screens: &[(String, Bounds)]) -> Manner {
    let Some((name, bounds)) = screen_of(area, screens) else {
        return Manner::default();
    };
    let whole = area == *bounds || Some(area) == free;
    Manner {
        display: Some(name.clone()),
        area: (!whole).then(|| moved(area, [-bounds[0], -bounds[1]])),
        part: free.and_then(|free| part(area, free)),
        maximized: whole,
        ..Manner::default()
    }
}

/// Where a window with this place has to go for that manner.
pub fn target(
    manner: &Manner,
    now: Bounds,
    free: Option<Bounds>,
    screens: &[(String, Bounds)],
) -> Option<Bounds> {
    let here = screen_of(now, screens);
    let named = |name: &String| screens.iter().find(|(own, _)| own == name);
    let there = manner.display.as_ref().and_then(named).or(here)?;
    if Some(there) == here {
        let zone = manner.part.zip(free);
        if let Some(zone) = zone.and_then(|(part, free)| layouts::zone(part, free)) {
            return Some(zone);
        }
    }
    let corner = [there.1[0], there.1[1]];
    match manner.area {
        Some(area) => Some(inside(moved(area, corner), there.1)),
        // It is made large on the display that it is on.
        None if Some(there) != here => Some(inside(now, there.1)),
        None => None,
    }
}

/// The same place on a display with this corner.
pub fn moved([left, top, right, bottom]: Bounds, [x, y]: [i32; 2]) -> Bounds {
    [left + x, top + y, right + x, bottom + y]
}

/// The same size inside of `room`, smaller if it has to be.
pub fn inside([left, top, right, bottom]: Bounds, room: Bounds) -> Bounds {
    let along = |from: i32, to: i32, start: i32, end: i32| {
        let size = (to - from).min(end - start).max(0);
        let from = from.clamp(start, end - size);
        (from, from + size)
    };
    let (left, right) = along(left, right, room[0], room[2]);
    let (top, bottom) = along(top, bottom, room[1], room[3]);
    [left, top, right, bottom]
}

/// How a window opens, in the words of Settings.
pub fn says(manner: &Manner) -> String {
    let mut parts = Vec::new();
    if manner.maximized {
        parts.push("Maximized".to_owned());
    } else if let Some(part) = manner.part {
        let known = layouts::OPTIONS
            .iter()
            .find(|(command, _)| *command == part);
        parts.extend(known.map(|(_, name)| (*name).to_owned()));
    } else if let Some([left, top, right, bottom]) = manner.area {
        parts.push(format!("{} × {}", right - left, bottom - top));
    }
    if manner.everywhere {
        parts.push("on all workspaces".to_owned());
    } else if let Some(number) = manner.workspace {
        parts.push(format!("on workspace {}", number + 1));
    }
    if manner.on_top {
        parts.push("always on top".to_owned());
    }
    if let Some(percent) = manner.solid {
        parts.push(format!("{percent} % solid"));
    }
    parts.join(", ")
}

/// Which open window takes which place of a set, and what has to be started.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// The number of the member and of the open window.
    pub open: Vec<(usize, usize)>,
    pub missing: Vec<usize>,
}

/// `open` has the app of each open window.
pub fn plan(set: &Set, open: &[String]) -> Plan {
    let mut plan = Plan::default();
    let mut taken = vec![false; open.len()];
    for (number, member) in set.windows.iter().enumerate() {
        let same = |at: &usize| !taken[*at] && open[*at] == member.app;
        match (0..open.len()).find(same) {
            Some(at) => {
                taken[at] = true;
                plan.open.push((number, at));
            }
            None => plan.missing.push(number),
        }
    }
    plan
}

/// Where the next windows go, on desktops that place new windows themselves.
#[derive(Default)]
pub struct Waiting {
    /// The windows that were there before. `None` until the first look.
    known: Option<Vec<(isize, u32)>>,
    expected: Vec<(Instant, String, Manner)>,
}

impl Waiting {
    pub fn expect(&mut self, app: String, manner: Manner) {
        self.expected.push((Instant::now(), app, manner));
    }

    /// The windows that were not there the last time.
    pub fn news(&mut self, open: Vec<(isize, u32)>) -> Vec<(isize, u32)> {
        let known = self.known.replace(open.clone());
        // Windows from before the start stay where they are.
        let Some(known) = known else {
            return Vec::new();
        };
        let mut new = open;
        new.retain(|window| !known.contains(window));
        new
    }

    /// How a new window of this app opens.
    pub fn manner(&mut self, app: &str, saved: &Saved) -> Option<Manner> {
        if app.is_empty() {
            return None;
        }
        self.expected
            .retain(|(since, ..)| since.elapsed() < LONGEST);
        match self.expected.iter().position(|(_, own, _)| own == app) {
            Some(at) => Some(self.expected.remove(at).2),
            None => saved.rule(app).map(|rule| rule.manner.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(app: &str) -> Member {
        Member {
            app: app.to_lowercase(),
            name: app.to_owned(),
            ..Member::default()
        }
    }

    fn set(name: &str, apps: &[&str]) -> Set {
        Set {
            name: name.into(),
            windows: apps.iter().map(|app| member(app)).collect(),
        }
    }

    #[test]
    fn open_windows_are_used_before_new_ones_are_started() {
        let work = set("Work", &["Files", "Web", "Files", "Mail"]);
        let open = ["web", "files", "clock"].map(str::to_owned);
        let wanted = Plan {
            open: vec![(0, 1), (1, 0)],
            missing: vec![2, 3],
        };
        assert_eq!(plan(&work, &open), wanted);
        assert_eq!(plan(&work, &[]).missing, [0, 1, 2, 3]);
    }

    #[test]
    fn a_set_gets_a_name_of_its_own() {
        let mut saved = Saved::default();
        let two = set("", &["Files", "Web", "Files"]);
        assert_eq!(two.apps(), "Files, Web");
        assert_eq!(saved.name_for(&two), "Files and Web");
        saved.change(&Change::Set(set("Files and Web", &["Files"])));
        assert_eq!(saved.name_for(&two), "Files and Web 2");
        let four = set("", &["A", "B", "C", "D"]);
        assert_eq!(saved.name_for(&four), "A, B and 2 more");
        // The same name takes the place of the old one.
        saved.change(&Change::Set(set("Files and Web", &["Web"])));
        assert_eq!(saved.sets, [set("Files and Web", &["Web"])]);
        saved.change(&Change::Remove("Files and Web".into()));
        assert_eq!(saved, Saved::default());
    }

    #[test]
    fn an_app_has_one_rule() {
        let mut saved = Saved::default();
        let rule = |workspace| Rule {
            app: "web".into(),
            name: "Web".into(),
            manner: Manner {
                workspace: Some(workspace),
                ..Manner::default()
            },
        };
        saved.change(&Change::Rule(rule(1)));
        saved.change(&Change::Rule(rule(2)));
        assert_eq!(saved.rules, [rule(2)]);
        assert_eq!(saved.rule("files"), None);
        saved.change(&Change::Forget("web".into()));
        assert_eq!(saved.rules, []);
    }

    #[test]
    fn a_place_is_told_in_words() {
        let free = [0, 0, 1920, 1040];
        assert_eq!(part([960, 0, 1920, 1040], free), Some(Command::Right));
        assert_eq!(part([2, 1, 959, 1039], free), Some(Command::Left));
        assert_eq!(part([100, 100, 900, 700], free), None);
        assert_eq!(part(free, free), None);
        let mut manner = Manner {
            area: Some([100, 100, 900, 700]),
            workspace: Some(1),
            on_top: true,
            ..Manner::default()
        };
        assert_eq!(says(&manner), "800 × 600, on workspace 2, always on top");
        manner.part = Some(Command::Left);
        manner.everywhere = true;
        manner.on_top = false;
        assert_eq!(says(&manner), "Left half, on all workspaces");
        assert_eq!(says(&Manner::default()), "");
    }

    #[test]
    fn a_window_goes_back_to_where_it_was() {
        let screens = [
            ("A".to_owned(), [0, 0, 1920, 1080]),
            ("B".to_owned(), [1920, 0, 3200, 1000]),
        ];
        let free = Some([0, 0, 1920, 1040]);
        let small = [2020, 100, 2820, 700];
        let on_b = manner(small, Some([1920, 0, 3200, 960]), &screens);
        assert_eq!(on_b.display.as_deref(), Some("B"));
        assert_eq!(on_b.area, Some([100, 100, 900, 700]));
        let now = [10, 10, 500, 400];
        assert_eq!(target(&on_b, now, free, &screens), Some(small));
        // Without that display it goes to the same place on this one.
        let one = &screens[..1];
        assert_eq!(target(&on_b, now, free, one), on_b.area);
        let left = manner([0, 0, 960, 1040], free, &screens);
        assert_eq!(left.part, Some(Command::Left));
        // The bar has become larger.
        let less = Some([0, 0, 1920, 1000]);
        let zone = target(&left, now, less, &screens);
        assert_eq!(zone, Some([0, 0, 960, 1000]));
        let large = manner([0, 0, 1920, 1040], free, &screens);
        assert_eq!((large.maximized, large.area), (true, None));
        assert_eq!(target(&large, now, free, &screens), None);
        let there = target(&large, small, None, &screens);
        assert_eq!(there, Some([1120, 100, 1920, 700]));
        assert_eq!(manner(small, None, &[]), Manner::default());
    }

    #[test]
    fn a_window_stays_on_its_display() {
        let room = [1920, 0, 3200, 1000];
        let at = moved([100, 100, 900, 700], [1920, 0]);
        assert_eq!(at, [2020, 100, 2820, 700]);
        assert_eq!(inside(at, room), at);
        assert_eq!(inside([0, 0, 800, 600], room), [1920, 0, 2720, 600]);
        assert_eq!(inside([3000, 900, 5000, 2000], room), room);
    }

    #[test]
    fn only_new_windows_are_placed() {
        let mut waiting = Waiting::default();
        assert_eq!(waiting.news(vec![(1, 1), (2, 1)]), []);
        assert_eq!(waiting.news(vec![(2, 1), (3, 1)]), [(3, 1)]);
        // The same number can belong to another program later.
        assert_eq!(waiting.news(vec![(2, 9), (3, 1)]), [(2, 9)]);
        let mut saved = Saved::default();
        let rule = Rule {
            app: "web".into(),
            ..Rule::default()
        };
        saved.change(&Change::Rule(rule));
        let left = Manner {
            part: Some(Command::Left),
            ..Manner::default()
        };
        waiting.expect("web".into(), left.clone());
        assert_eq!(waiting.manner("web", &saved), Some(left));
        assert_eq!(waiting.manner("web", &saved), Some(Manner::default()));
        assert_eq!(waiting.manner("files", &saved), None);
        assert_eq!(waiting.manner("", &saved), None);
    }

    #[test]
    fn what_cannot_be_read_is_nothing() {
        for text in ["", "[1]", r#"{"sets":3}"#] {
            let saved: Saved = serde_json::from_str(text).unwrap_or_default();
            assert_eq!(saved, Saved::default(), "{text}");
        }
    }
}
