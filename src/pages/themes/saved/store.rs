//! What a saved look holds, and the file with all of them.
#[cfg(target_os = "linux")]
use super::behind::Behind;
use crate::{
    art, looks,
    model::{Appearance, Brightness, Model},
};
use eframe::egui::Context;
use serde_json::{Map, Value, json};
use std::{fs, io, path::PathBuf};
use wiz_ui::{Corners, Frame, Line, Look, Product, theme};

const VERSION: u64 = 1;
/// A longer name does not fit below its picture.
const LONGEST_NAME: usize = 40;
const FIRST_NAME: &str = "My look";

/// The options that belong to a look. All others stay as they are.
const FIELDS: &[&str] = &[
    "brightness",
    "light_from",
    "light_until",
    "accent_from_picture",
    "see_through",
    "text_size",
    "room",
    "left",
    "launcher",
    "start_button",
    "start_mark",
    "start_size",
    "search",
    "show_pins",
    "bar_size",
    "bar_position",
    "bar_shape",
    "hide_bar",
    "group_windows",
    "show_date",
    "sunset_icons",
    "icon_size",
    "own_picture",
];

#[derive(Clone, Debug)]
pub struct Saved {
    pub name: String,
    /// Only `FIELDS` of it mean something.
    pub options: Appearance,
    pub painting: usize,
    pub contrast: bool,
    /// The colors: a theme, a color of one's own beside it, or each app's own.
    pub theme: Option<Product>,
    pub accent: Option<eframe::egui::Color32>,
    /// The corners of windows and the line around them.
    pub frame: Frame,
    /// What is behind the icons. `None` where the system keeps it elsewhere.
    #[cfg(target_os = "linux")]
    pub behind: Option<Behind>,
}

impl Saved {
    /// How it looks now. What is behind the icons takes longer to find out.
    pub fn of(m: &Model, ctx: &Context) -> Self {
        let look = theme::look(ctx);
        Self {
            name: FIRST_NAME.into(),
            options: m.appearance,
            painting: m.theme,
            contrast: look.contrast,
            theme: theme::selected(ctx),
            accent: look.accent,
            frame: look.frame,
            #[cfg(target_os = "linux")]
            behind: None,
        }
    }

    /// Changes everything but what is behind the icons.
    pub fn put(&self, m: &mut Model, ctx: &Context) {
        m.choose_colors(ctx, self.theme);
        if m.theme_error.is_some() {
            return;
        }
        m.appearance = self.on(m.appearance);
        if !self.options.own_picture {
            m.theme = self.painting;
        }
        let look = looks::wanted(&m.appearance, self.look(false));
        m.choose_look(ctx, look);
    }

    /// These options, and the rest of `others`.
    fn on(&self, others: Appearance) -> Appearance {
        let mine = map(&self.options);
        let take = |all, field: &&str| match mine.get(*field) {
            Some(value) => with(all, field, value),
            None => all,
        };
        FIELDS.iter().fold(others, take)
    }

    pub fn look(&self, light: bool) -> Look {
        Look {
            light,
            contrast: self.contrast,
            accent: self.accent,
            frame: self.frame,
        }
    }

    /// Whether both look the same, whatever they are called.
    pub fn same(&self, other: &Self) -> bool {
        let from_picture = self.options.accent_from_picture;
        let colors = |saved: &Self| (saved.contrast, (!from_picture).then_some(saved.colors()));
        #[cfg(target_os = "linux")]
        let behind = match (&self.behind, &other.behind) {
            _ if !self.options.own_picture => true,
            (Some(one), Some(other)) => one.same(other),
            // It is not known, or not ours to change.
            _ => true,
        };
        #[cfg(not(target_os = "linux"))]
        let behind = true;
        behind
            && colors(self) == colors(other)
            && self.frame == other.frame
            && self.on(other.options) == other.options
            && (self.options.own_picture || self.painting == other.painting)
    }

    fn colors(&self) -> (Option<Product>, Option<eframe::egui::Color32>) {
        // Beside a color of one's own the theme is only for older apps.
        let theme = self.theme.filter(|_| self.accent.is_none());
        (theme, self.accent)
    }

    pub fn json(&self) -> Map<String, Value> {
        let mut options = map(&self.options);
        options.retain(|field, _| FIELDS.contains(&field.as_str()));
        let mut all = Map::new();
        all.insert("name".into(), json!(self.name));
        all.insert("options".into(), Value::Object(options));
        all.insert("painting".into(), json!(self.painting));
        all.insert("contrast".into(), json!(self.contrast));
        all.insert("theme".into(), json!(self.theme.map(Product::name)));
        all.insert("accent".into(), json!(self.accent.map(looks::to_hex)));
        all.insert("corners".into(), json!(self.frame.corners.key()));
        all.insert("line".into(), json!(self.frame.line.key()));
        all
    }

    /// The parts that are safe from anywhere. A part that is missing or has an
    /// unknown value is as it was at first.
    pub fn read(value: &Value) -> Option<Self> {
        let value = value.as_object()?;
        let text = |name: &str| value.get(name).and_then(Value::as_str);
        let wanted = value.get("options")?.as_object()?;
        let take = |all, field: &&str| match wanted.get(*field) {
            Some(value) => with(all, field, value),
            None => all,
        };
        let accent = text("accent").and_then(looks::from_hex);
        let mut themes = Product::ALL.into_iter();
        let theme = themes.find(|product| text("theme") == Some(product.name()));
        let painting = value.get("painting").and_then(Value::as_u64);
        Some(Self {
            name: name(text("name").unwrap_or_default()),
            options: FIELDS.iter().fold(Appearance::default(), take),
            painting: painting
                .and_then(|at| usize::try_from(at).ok())
                .filter(|at| *at < art::THEMES.len())
                .unwrap_or(0),
            contrast: value.get("contrast").and_then(Value::as_bool) == Some(true),
            theme: theme.or(accent.map(wiz_ui::palette::nearest)),
            accent,
            frame: Frame {
                corners: text("corners")
                    .and_then(Corners::from_key)
                    .unwrap_or_default(),
                line: text("line").and_then(Line::from_key).unwrap_or_default(),
            },
            #[cfg(target_os = "linux")]
            behind: None,
        })
    }
}

fn map(options: &Appearance) -> Map<String, Value> {
    match serde_json::to_value(options) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

/// The options with one of them changed, or as they were when it cannot be so.
fn with(options: Appearance, field: &str, value: &Value) -> Appearance {
    let hour = field.starts_with("light_");
    if hour && value.as_u64().is_none_or(|hour| hour > 23) {
        return options;
    }
    let mut all = map(&options);
    all.insert(field.to_owned(), value.clone());
    let Ok(new) = serde_json::from_value::<Appearance>(Value::Object(all)) else {
        return options;
    };
    // Only Windows has a look for its apps that could be followed.
    let unknown = new.brightness == Brightness::System && !cfg!(windows);
    // A value the option cannot hold comes back as something else.
    if unknown || map(&new).get(field) != Some(value) {
        return options;
    }
    new
}

/// A name as it is shown, from what somebody typed or a file says.
pub fn name(text: &str) -> String {
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    let text: String = text.trim().chars().take(LONGEST_NAME).collect();
    match text.trim_end() {
        "" => FIRST_NAME.into(),
        text => text.into(),
    }
}

/// `wanted`, with a number when another look has that name.
pub fn free_name(wanted: &str, looks: &[Saved]) -> String {
    let taken = |name: &str| looks.iter().any(|look| look.name == name);
    let numbered = (2..).map(|number| format!("{wanted} {number}"));
    let mut names = std::iter::once(wanted.to_owned()).chain(numbered);
    names.find(|name| !taken(name)).unwrap_or_default()
}

fn path() -> Option<PathBuf> {
    Some(shellwiz::settings_dir()?.join("looks.json"))
}

pub fn load() -> Vec<Saved> {
    let text = path().and_then(|path| fs::read(path).ok());
    let all: Option<Value> = text.and_then(|text| serde_json::from_slice(&text).ok());
    let looks = all.as_ref().and_then(|all| all.get("looks")?.as_array());
    let read = |value: &Value| {
        #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
        let mut look = Saved::read(value)?;
        #[cfg(target_os = "linux")]
        {
            look.behind = value.get("behind").map(Behind::read);
        }
        Some(look)
    };
    looks.into_iter().flatten().filter_map(read).collect()
}

pub fn store(looks: &[Saved]) -> Result<(), String> {
    let write = || -> io::Result<()> {
        let path = path().ok_or(io::ErrorKind::NotFound)?;
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let one = |look: &Saved| {
            #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
            let mut all = look.json();
            #[cfg(target_os = "linux")]
            if let Some(behind) = &look.behind {
                all.insert("behind".into(), behind.json());
            }
            Value::Object(all)
        };
        let looks: Vec<_> = looks.iter().map(one).collect();
        let text = format!("{:#}\n", json!({"version": VERSION, "looks": looks}));
        let draft = path.with_extension("new");
        fs::write(&draft, text)?;
        fs::rename(draft, path)
    };
    write().map_err(|error| format!("The looks could not be saved: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{BarPosition, StartSize};
    use eframe::egui::Color32;

    fn evening() -> Saved {
        Saved {
            name: "Evening".into(),
            options: Appearance {
                brightness: Brightness::Light,
                bar_position: BarPosition::Left,
                start_size: StartSize::Full,
                own_picture: false,
                // Not a part of the look.
                clock_12h: true,
                ..Appearance::default()
            },
            painting: 2,
            contrast: true,
            theme: Some(Product::CopyWiz),
            accent: Some(Color32::from_rgb(255, 136, 0)),
            frame: Frame {
                corners: Corners::Small,
                line: Line::Thick,
            },
            #[cfg(target_os = "linux")]
            behind: None,
        }
    }

    #[test]
    fn every_field_is_an_option() {
        let all = map(&Appearance::default());
        for field in FIELDS {
            assert!(all.contains_key(*field), "{field}");
        }
    }

    #[test]
    fn a_look_comes_back_as_it_was_and_leaves_the_rest_alone() {
        let look = evening();
        let again = Saved::read(&Value::Object(look.json())).unwrap();
        assert!(again.same(&look) && look.same(&again));
        assert_eq!(again.name, "Evening");
        assert_eq!(again.theme, Some(Product::CopyWiz));
        let others = Appearance {
            clock_seconds: true,
            ..Appearance::default()
        };
        let on = again.on(others);
        assert_eq!(on.bar_position, BarPosition::Left);
        // The theme of a new profile is not among those to choose from.
        let first = Saved {
            theme: Some(Product::ShellWiz),
            accent: None,
            ..look
        };
        assert!(
            Saved::read(&Value::Object(first.json()))
                .unwrap()
                .same(&first)
        );
        assert!(on.clock_seconds && !on.clock_12h);
    }

    #[test]
    fn a_change_is_noticed() {
        let look = evening();
        let changed = |change: fn(&mut Saved)| {
            let mut other = evening();
            change(&mut other);
            !look.same(&other)
        };
        assert!(changed(|look| look.painting = 0));
        assert!(changed(|look| look.contrast = false));
        assert!(changed(|look| look.accent = None));
        assert!(changed(|look| look.frame.corners = Corners::Square));
        assert!(changed(|look| look.frame.line = Line::Thin));
        assert!(changed(|look| look.options.left ^= true));
        assert!(!changed(|look| look.name = "Morning".into()));
        assert!(!changed(|look| look.options.clock_12h = false));
        // The theme beside a color of one's own changes nothing people see.
        assert!(!changed(|look| look.theme = None));
    }

    #[test]
    fn a_strange_file_only_changes_what_it_can() {
        let look = Saved::read(&json!({
            "name": "\u{7}  \n",
            "options": {
                "bar_size": "Enormous", "light_from": 99, "left": true,
                "brightness": if cfg!(windows) { "Moon" } else { "System" },
                "own_lock": true, "clipboard_history": true,
            },
            "painting": 77, "theme": "../x", "accent": "red",
            "corners": "star", "line": 3,
        }));
        let look = look.unwrap();
        assert_eq!(look.name, FIRST_NAME);
        let expected = Appearance {
            left: true,
            ..Appearance::default()
        };
        assert_eq!(look.options, expected);
        assert_eq!((look.painting, look.theme, look.accent), (0, None, None));
        assert_eq!(look.frame, Frame::default());
        assert!(Saved::read(&json!([1])).is_none() && Saved::read(&json!({})).is_none());
    }

    #[test]
    fn names_stay_short_and_different() {
        assert_eq!(name(&"x".repeat(90)).len(), LONGEST_NAME);
        assert_eq!(free_name("Evening", &[]), "Evening");
        let two = Saved {
            name: "Evening 2".into(),
            ..evening()
        };
        assert_eq!(free_name("Evening", &[evening(), two]), "Evening 3");
    }
}
