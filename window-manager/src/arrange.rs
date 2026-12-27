//! How the displays stand next to each other: what is right, what is chosen
//! without asking, and what was chosen the last time.

use std::{
    fs,
    io::{self, Write as _},
    path::Path,
};

use serde::{Deserialize, Serialize};

use crate::messages::{Arranged, Bounds, Refused, Shape};

/// The least room in units that people can still work with.
const LEAST: [i32; 2] = [640, 480];

/// A display that is plugged in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known {
    /// Finds it again another day.
    pub id: String,
    /// The plug, for example "DP-1".
    pub name: String,
    pub maker: String,
    pub model: String,
    pub serial: String,
    /// It belongs to the computer.
    pub builtin: bool,
    pub shapes: Vec<Shape>,
    pub preferred: usize,
    /// How large the picture is. 0 when it is not known.
    pub millimeters: [i32; 2],
}

/// The size in units, after it was scaled and turned.
pub fn room(shape: Shape, scale: f64, turn: u8) -> [i32; 2] {
    let side = |pixels: i32| (f64::from(pixels) / scale).round() as i32;
    let [width, height] = [side(shape[0]), side(shape[1])];
    if turn % 2 == 1 {
        [height, width]
    } else {
        [width, height]
    }
}

pub fn area(display: &Arranged) -> Bounds {
    let [width, height] = room(display.shape, display.scale, display.turn);
    let [x, y] = display.at;
    [x, y, x.saturating_add(width), y.saturating_add(height)]
}

/// Names that stay the same when the cables change, as long as no two displays
/// have the same one.
pub fn name_them(displays: &mut [Known]) {
    let own = |display: &Known| {
        let parts = [&display.maker, &display.model, &display.serial];
        parts.map(String::as_str).join(" ").trim().to_owned()
    };
    let all: Vec<String> = displays.iter().map(own).collect();
    for (index, display) in displays.iter_mut().enumerate() {
        let same = all.iter().filter(|other| **other == all[index]).count();
        display.id = if all[index].is_empty() || same > 1 {
            format!("{} {}", all[index], display.name).trim().to_owned()
        } else {
            all[index].clone()
        };
    }
}

/// A scale at which text has about the size it has on paper.
fn guess(display: &Known, shape: Shape) -> f64 {
    let [wide, high] = display.millimeters;
    // Some name the shape of the picture instead of its size, like 16 to 9.
    if wide < 100 || high < 60 {
        return 1.0;
    }
    let per_inch = f64::from(shape[0]) / (f64::from(wide) / 25.4);
    let scale = match per_inch {
        ..135.0 => 1.0,
        ..170.0 => 1.5,
        ..260.0 => 2.0,
        _ => 3.0,
    };
    let [width, height] = room(shape, scale, 0);
    if width < 1024 || height < 640 {
        1.0
    } else {
        scale
    }
}

/// Side by side in the order they were found, each as it likes to be.
pub fn first(displays: &[Known], scale: Option<f64>) -> Vec<Arranged> {
    let mut x = 0;
    let usable = displays.iter().filter_map(|display| {
        let shape = display.shapes.get(display.preferred);
        Some((display, *shape.or(display.shapes.first())?))
    });
    let all = usable.enumerate().map(|(index, (display, shape))| {
        let scale = scale.unwrap_or_else(|| guess(display, shape));
        let at = [x, 0];
        x += room(shape, scale, 0)[0];
        Arranged {
            name: display.name.clone(),
            shape,
            at,
            scale,
            turn: 0,
            primary: index == 0,
        }
    });
    all.collect()
}

/// Whether two areas have a piece of an edge in common.
fn touch(a: Bounds, b: Bounds) -> bool {
    let shared = |from: usize| a[from].max(b[from]) < a[from + 2].min(b[from + 2]);
    let beside = a[2] == b[0] || b[2] == a[0];
    let above = a[3] == b[1] || b[3] == a[1];
    beside && shared(1) || above && shared(0)
}

fn overlap(a: Bounds, b: Bounds) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// Says whether these displays can be set up like this. The answer has the
/// primary one first, and starts at the corner of the desktop.
pub fn check(wanted: &[Arranged], displays: &[Known]) -> Result<Vec<Arranged>, Refused> {
    if wanted.is_empty() {
        return Err(Refused::Changed);
    }
    for (index, one) in wanted.iter().enumerate() {
        let known = displays.iter().find(|known| known.name == one.name);
        let twice = wanted[..index].iter().any(|other| other.name == one.name);
        if twice || !known.is_some_and(|known| known.shapes.contains(&one.shape)) {
            return Err(Refused::Changed);
        }
        let right = (0.5..=4.0).contains(&one.scale) && one.turn < 8;
        let far = one.at.iter().any(|side| side.unsigned_abs() > 100_000);
        if !right || far {
            return Err(Refused::Scale);
        }
        let [width, height] = room(one.shape, one.scale, one.turn);
        // A small display can have less, but nobody makes it smaller.
        if one.scale > 1.0 && (width.max(height) < LEAST[0] || width.min(height) < LEAST[1]) {
            return Err(Refused::Scale);
        }
    }
    let areas: Vec<Bounds> = wanted.iter().map(area).collect();
    // From the first one, step by step, to all that touch it.
    let mut reached = vec![0];
    let mut next = 0;
    while let Some(&from) = reached.get(next) {
        next += 1;
        for to in 0..areas.len() {
            // Two with the same area show the same picture.
            let same = areas[from] == areas[to];
            if !same && overlap(areas[from], areas[to]) {
                return Err(Refused::Overlap);
            }
            if !reached.contains(&to) && (same || touch(areas[from], areas[to])) {
                reached.push(to);
            }
        }
    }
    if reached.len() < areas.len() {
        return Err(Refused::Apart);
    }
    let corner = [0, 1].map(|side| areas.iter().map(|area| area[side]).min().unwrap_or(0));
    let mut all = wanted.to_vec();
    let primary = all.iter().position(|one| one.primary).unwrap_or(0);
    all.swap(0, primary);
    for (index, one) in all.iter_mut().enumerate() {
        one.primary = index == 0;
        one.at = [one.at[0] - corner[0], one.at[1] - corner[1]];
    }
    Ok(all)
}

/// The same layout without these displays. The others move together.
pub fn without(layout: &[Arranged], gone: impl Fn(&str) -> bool) -> Vec<Arranged> {
    let left = layout.iter().filter(|one| !gone(&one.name));
    let mut left: Vec<Arranged> = left.cloned().collect();
    let mut placed: Vec<Bounds> = Vec::new();
    left.sort_by_key(|one| (one.at[0], one.at[1]));
    for one in &mut left {
        let own = area(one);
        let fits = !placed
            .iter()
            .any(|other| *other != own && overlap(*other, own))
            && placed
                .iter()
                .any(|other| *other == own || touch(*other, own));
        if !placed.is_empty() && !fits {
            let end = placed.iter().map(|area| area[2]).max().unwrap_or(0);
            one.at = [end, placed[0][1]];
        }
        placed.push(area(one));
    }
    if !left.iter().any(|one| one.primary)
        && let Some(one) = left.first_mut()
    {
        one.primary = true;
    }
    left
}

/// The layouts that people chose, one for every set of displays.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    layouts: Vec<Layout>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Layout {
    /// The IDs of all that were plugged in, sorted.
    displays: Vec<String>,
    /// Those that were on. The name is the ID here.
    on: Vec<Arranged>,
}

/// More sets of displays than anybody has.
const SETS: usize = 32;

impl Memory {
    pub fn read(path: &Path) -> Self {
        match fs::read(path) {
            Ok(text) => serde_json::from_slice(&text).unwrap_or_else(|error| {
                eprintln!("The saved displays cannot be read: {error}");
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    /// Writes a new file next to the old one first, so that one is always whole.
    pub fn write(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let new = path.with_extension("new");
        let mut file = fs::File::create(&new)?;
        file.write_all(&serde_json::to_vec_pretty(self)?)?;
        file.sync_all()?;
        fs::rename(new, path)
    }

    fn set(displays: &[Known]) -> Vec<String> {
        let mut ids: Vec<String> = displays.iter().map(|known| known.id.clone()).collect();
        ids.sort();
        ids
    }

    /// What was chosen for exactly these displays, when it still fits them.
    pub fn find(&self, displays: &[Known]) -> Option<Vec<Arranged>> {
        let set = Self::set(displays);
        let layout = self.layouts.iter().find(|layout| layout.displays == set)?;
        let mut all = layout.on.clone();
        for one in &mut all {
            let known = displays.iter().find(|known| known.id == one.name)?;
            one.name.clone_from(&known.name);
        }
        check(&all, displays).ok()
    }

    pub fn keep(&mut self, displays: &[Known], on: &[Arranged]) {
        let set = Self::set(displays);
        self.layouts.retain(|layout| layout.displays != set);
        let mut on = on.to_vec();
        for one in &mut on {
            if let Some(known) = displays.iter().find(|known| known.name == one.name) {
                one.name.clone_from(&known.id);
            }
        }
        self.layouts.insert(0, Layout { displays: set, on });
        self.layouts.truncate(SETS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LARGE: Shape = [2560, 1440, 60_000];
    const SMALL: Shape = [1920, 1080, 60_000];

    fn display(name: &str, serial: &str) -> Known {
        Known {
            name: name.into(),
            maker: "ABC".into(),
            model: "Panel".into(),
            serial: serial.into(),
            shapes: vec![SMALL, LARGE],
            ..Known::default()
        }
    }

    fn pair() -> Vec<Known> {
        let mut displays = vec![display("DP-1", "1"), display("DP-2", "2")];
        name_them(&mut displays);
        displays
    }

    fn at(name: &str, x: i32, y: i32) -> Arranged {
        Arranged {
            name: name.into(),
            shape: SMALL,
            at: [x, y],
            scale: 1.0,
            turn: 0,
            primary: name == "DP-1",
        }
    }

    #[test]
    fn new_displays_stand_side_by_side() {
        let all = first(&pair(), None);
        assert_eq!((all[0].at, all[1].at), ([0, 0], [1920, 0]));
        assert!(all[0].primary && !all[1].primary);
        assert_eq!(check(&all, &pair()), Ok(all));
        assert!(first(&[Known::default()], None).is_empty());
    }

    #[test]
    fn a_sharp_display_starts_larger() {
        let sharp = Known {
            shapes: vec![[3840, 2160, 60_000]],
            millimeters: [340, 190],
            ..display("eDP-1", "3")
        };
        assert_eq!(first(std::slice::from_ref(&sharp), None)[0].scale, 3.0);
        assert_eq!(
            first(std::slice::from_ref(&sharp), Some(1.25))[0].scale,
            1.25
        );
        let desk = Known {
            millimeters: [600, 340],
            ..display("DP-1", "1")
        };
        assert_eq!(guess(&desk, LARGE), 1.0);
        // Only the shape is named here.
        let odd = Known {
            millimeters: [16, 9],
            ..sharp
        };
        assert_eq!(guess(&odd, LARGE), 1.0);
    }

    #[test]
    fn displays_have_to_touch_and_not_to_cover_each_other() {
        let known = pair();
        let try_at = |x, y| check(&[at("DP-1", 0, 0), at("DP-2", x, y)], &known).map(drop);
        assert_eq!(try_at(1920, 500), Ok(()));
        assert_eq!(try_at(0, -1080), Ok(()));
        // The same place is the same picture.
        assert_eq!(try_at(0, 0), Ok(()));
        assert_eq!(try_at(1919, 0), Err(Refused::Overlap));
        assert_eq!(try_at(1921, 0), Err(Refused::Apart));
        // Only a corner.
        assert_eq!(try_at(1920, 1080), Err(Refused::Apart));
    }

    #[test]
    fn the_primary_one_comes_first_and_the_corner_is_zero() {
        let known = pair();
        let mut wanted = [at("DP-1", 0, 0), at("DP-2", -1920, 0)];
        let all = check(&wanted, &known).unwrap();
        assert_eq!((all[0].name.as_str(), all[0].at), ("DP-1", [1920, 0]));
        assert_eq!(all[1].at, [0, 0]);
        wanted[0].primary = false;
        wanted[1].primary = true;
        assert_eq!(check(&wanted, &known).unwrap()[0].name, "DP-2");
    }

    #[test]
    fn nonsense_is_refused() {
        let known = pair();
        let one = at("DP-1", 0, 0);
        let is = |change: fn(&mut Arranged)| {
            let mut wrong = one.clone();
            change(&mut wrong);
            check(&[wrong], &known).map(drop)
        };
        assert_eq!(is(|_| ()), Ok(()));
        assert_eq!(is(|one| one.name = "DP-9".into()), Err(Refused::Changed));
        assert_eq!(is(|one| one.shape = [1, 1, 1]), Err(Refused::Changed));
        assert_eq!(is(|one| one.scale = f64::NAN), Err(Refused::Scale));
        assert_eq!(is(|one| one.scale = 4.0), Err(Refused::Scale));
        assert_eq!(is(|one| one.turn = 8), Err(Refused::Scale));
        assert_eq!(is(|one| one.at = [i32::MIN, 0]), Err(Refused::Scale));
        assert_eq!(check(&[], &known), Err(Refused::Changed));
        assert_eq!(check(&[one.clone(), one], &known), Err(Refused::Changed));
    }

    #[test]
    fn a_turned_display_is_high() {
        assert_eq!(room(SMALL, 1.5, 1), [720, 1280]);
        assert_eq!(room(SMALL, 1.5, 2), [1280, 720]);
    }

    #[test]
    fn the_others_close_the_gap() {
        let three = [at("DP-1", 0, 0), at("DP-2", 1920, 0), at("DP-3", 3840, 0)];
        let left = without(&three, |name| name == "DP-2");
        assert_eq!((left[0].at, left[1].at), ([0, 0], [1920, 0]));
        let left = without(&three, |name| name == "DP-1");
        assert!(left[0].primary && left[0].name == "DP-2");
        assert_eq!((left[0].at, left[1].at), ([1920, 0], [3840, 0]));
        assert!(without(&three, |_| true).is_empty());
    }

    #[test]
    fn a_layout_is_found_again_at_other_plugs() {
        let known = pair();
        let mut memory = Memory::default();
        assert_eq!(memory.find(&known), None);
        let chosen = check(&[at("DP-1", 0, 0), at("DP-2", 0, 1080)], &known).unwrap();
        memory.keep(&known, &chosen);
        assert_eq!(memory.find(&known), Some(chosen.clone()));
        let mut swapped = vec![display("DP-2", "1"), display("DP-1", "2")];
        name_them(&mut swapped);
        let found = memory.find(&swapped).unwrap();
        assert_eq!((found[0].name.as_str(), found[1].at), ("DP-2", [0, 1080]));
        // Another set of displays has its own layout.
        assert_eq!(memory.find(&known[..1]), None);
        memory.keep(&known[..1], &chosen[..1]);
        assert_eq!(memory.find(&known), Some(chosen));
    }

    #[test]
    fn equal_displays_are_told_apart_by_their_plugs() {
        let mut displays = vec![display("DP-1", ""), display("DP-2", "")];
        name_them(&mut displays);
        assert_ne!(displays[0].id, displays[1].id);
        let mut nameless = vec![Known {
            name: "HDMI-A-1".into(),
            ..Known::default()
        }];
        name_them(&mut nameless);
        assert_eq!(nameless[0].id, "HDMI-A-1");
    }

    #[test]
    fn the_file_is_read_as_it_was_written() {
        let folder = std::env::temp_dir().join(format!("wiz-displays-{}", std::process::id()));
        let path = folder.join("deep").join("displays.json");
        let mut memory = Memory::default();
        memory.keep(&pair(), &first(&pair(), None));
        memory.write(&path).unwrap();
        assert_eq!(Memory::read(&path), memory);
        fs::write(&path, "not a layout").unwrap();
        assert_eq!(Memory::read(&path), Memory::default());
        fs::remove_dir_all(folder).unwrap();
    }
}
