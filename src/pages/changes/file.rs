//! The file of settings: what goes into it, and what loading it would change.
//! The file is somebody else's data, so nothing in it is used as it stands.
//! Rows and options are only looked up in our own tables.
use super::{
    native::{self, Table, Write},
    ours::{LOCK, OWN, Values},
    values,
};
use crate::{
    catalog::{Entry, Kind},
    pages::options::native::{Page, Row},
};
use serde_json::{Map, Value, json};
use std::{collections::HashSet, path::Path};

const VERSION: u64 = 1;
const FOREIGN: &str = "This is not a file of settings.";

/// Pinned apps by the names of their menu entries, which hold no folders.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Pins {
    pub start: Vec<String>,
    pub taskbar: Vec<String>,
}

impl Pins {
    pub fn of(start: &[Entry], taskbar: &[Entry]) -> Self {
        let names = |list: &[Entry]| list.iter().filter_map(name_of).collect();
        Self {
            start: names(start),
            taskbar: names(taskbar),
        }
    }

    fn json(&self) -> Value {
        json!({"start": self.start, "taskbar": self.taskbar})
    }

    fn read(value: Option<&Value>) -> Self {
        let names = |list: &str| {
            let found = value.and_then(|value| value.get(list)?.as_array());
            let found = found.into_iter().flatten().filter_map(Value::as_str);
            found.map(str::to_owned).collect()
        };
        Self {
            start: names("start"),
            taskbar: names("taskbar"),
        }
    }
}

pub fn name_of(app: &Entry) -> Option<String> {
    if app.kind != Kind::App {
        return None;
    }
    Some(Path::new(&app.path).file_name()?.to_str()?.to_owned())
}

/// Each row once, with the number of its table and its card.
pub fn rows(tables: &[Table]) -> Vec<(usize, &'static str, Row)> {
    let mut seen = HashSet::new();
    let all = tables.iter().enumerate().flat_map(|(at, table)| {
        native::rows(&table.now).map(move |(card, row)| (at, card.title, *row))
    });
    all.filter(|(_, _, row)| seen.insert(values::id(row)))
        .collect()
}

/// The text of a file with all settings.
pub fn compose(ours: &Values, tables: &[Table], pins: Option<&Pins>) -> String {
    let system: Vec<_> = rows(tables)
        .into_iter()
        .filter_map(|(at, _, row)| {
            let value = values::portable(&tables[at].now, &row)?;
            Some(json!({"row": values::id(&row), "value": value}))
        })
        .collect();
    let mut file = json!({"version": VERSION, "options": ours.map(), "system": system});
    if let Some(pins) = pins {
        file["pins"] = pins.json();
    }
    format!("{file:#}\n")
}

#[derive(Debug, PartialEq, Eq)]
pub struct Line {
    pub name: String,
    pub now: String,
    pub then: String,
}

/// What loading a file would do.
pub struct Plan {
    pub lines: Vec<Line>,
    pub writes: Vec<Write>,
    /// Our options as they will be.
    pub ours: Values,
    pub pin: Pins,
    pub unpin: Pins,
    /// What the file holds and this computer leaves alone.
    pub skipped: Vec<String>,
    /// The file that brings the present values back.
    pub before: String,
}

impl Plan {
    pub fn empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// The present state of this computer.
pub struct Here<'a> {
    pub ours: &'a Values,
    pub tables: &'a [Table],
    pub pins: &'a Pins,
    /// Names of the installed apps with what they are called.
    pub apps: &'a [(String, String)],
    pub zones: &'a [String],
    /// Options of ours that this computer does not have.
    pub hidden: &'a [&'static str],
    pub page_title: fn(&str) -> &'static str,
}

/// A name from a file, safe to show.
fn shown(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(60).collect()
}

fn parse(text: &str) -> Result<Map<String, Value>, String> {
    if text.len() as u64 > native::LARGEST {
        return Err("The file is too large to be a file of settings.".into());
    }
    let Ok(Value::Object(file)) = serde_json::from_str(text) else {
        return Err(FOREIGN.into());
    };
    match file.get("version").and_then(Value::as_u64) {
        Some(VERSION) => Ok(file),
        Some(newer) if newer > VERSION => {
            Err("This file comes from a newer version, so nothing was loaded.".into())
        }
        _ => Err(FOREIGN.into()),
    }
}

/// `undo` also takes away the pins that a load added, which only our own file
/// may ask for.
pub fn plan(text: &str, here: &Here<'_>, undo: bool) -> Result<Plan, String> {
    let file = parse(text)?;
    let mut plan = Plan {
        lines: Vec::new(),
        writes: Vec::new(),
        ours: here.ours.clone(),
        pin: Pins::default(),
        unpin: Pins::default(),
        skipped: Vec::new(),
        before: String::new(),
    };
    plan_ours(&file, here, undo, &mut plan);
    let kept = plan_system(&file, here, &mut plan);
    plan_pins(&file, here, undo, &mut plan);
    let mut before = json!({"version": VERSION, "system": kept});
    let old: Map<_, _> = here
        .ours
        .map()
        .into_iter()
        .filter(|(field, value)| plan.ours.map().get(field) != Some(value))
        .collect();
    before["options"] = Value::Object(old);
    before["unpin"] = plan.pin.json();
    plan.before = format!("{before:#}\n");
    Ok(plan)
}

fn plan_ours(file: &Map<String, Value>, here: &Here<'_>, undo: bool, plan: &mut Plan) {
    let Some(options) = file.get("options").and_then(Value::as_object) else {
        return;
    };
    let present = here.ours.map();
    for (field, value) in options {
        let Some(own) = OWN.iter().find(|own| own.field == field) else {
            plan.skipped.push(format!("{}: unknown", shown(field)));
            continue;
        };
        if present.get(own.field) == Some(value) {
            continue;
        }
        if here.hidden.contains(&own.field) {
            plan.skipped
                .push(format!("{}: not on this computer", own.title));
        } else if own.field == LOCK && !undo && value == &json!(true) {
            // How the screen is locked is not for a file to decide.
            plan.skipped
                .push(format!("{}: turn it on yourself", own.title));
        } else if plan.ours.set(own.field, value, here.zones) {
            let now = present.get(own.field).map(|now| own.words(now));
            plan.lines.push(Line {
                name: format!("{} · {}", (here.page_title)(own.page), own.title),
                now: now.unwrap_or_default(),
                then: own.words(value),
            });
        } else {
            plan.skipped
                .push(format!("{}: a value that cannot be used", own.title));
        }
    }
}

/// Returns the present values of the rows that will change.
fn plan_system(file: &Map<String, Value>, here: &Here<'_>, plan: &mut Plan) -> Vec<Value> {
    let listed = file.get("system").and_then(Value::as_array);
    let mut pages: Vec<Page> = here.tables.iter().map(|table| table.now.clone()).collect();
    let known = rows(here.tables);
    let mut done = HashSet::new();
    let mut kept = Vec::new();
    for entry in listed.into_iter().flatten() {
        let id = entry.get("row").and_then(Value::as_str).unwrap_or_default();
        let found = known.iter().find(|(_, _, row)| values::id(row) == id);
        let (Some((at, card, row)), Some(value)) = (found, entry.get("value")) else {
            plan.skipped
                .push(format!("{}: not on this computer", shown(id)));
            continue;
        };
        if !done.insert(id) {
            continue;
        }
        let present = values::portable(&here.tables[*at].now, row);
        if present.as_ref().is_some_and(|now| values::same(now, value)) {
            continue;
        }
        let name = format!(
            "{} · {card}: {}",
            (here.page_title)(here.tables[*at].page),
            row.title
        );
        let Some(changes) = values::accept(&mut pages[*at], row, value) else {
            let why = match present {
                Some(_) => "a value that cannot be used",
                None => "your own choice stays",
            };
            plan.skipped.push(format!("{name}: {why}"));
            continue;
        };
        let now = values::value(&here.tables[*at].now, row);
        let then = values::value(&pages[*at], row);
        if let (Some(now), Some(then), Some(present)) = (now, then, present) {
            plan.lines.push(Line {
                name,
                now: values::words(row, &now),
                then: values::words(row, &then),
            });
            kept.push(json!({"row": id, "value": present}));
            plan.writes.extend(changes.into_iter().map(Write::Set));
        }
    }
    kept
}

fn plan_pins(file: &Map<String, Value>, here: &Here<'_>, undo: bool, plan: &mut Plan) {
    let wanted = Pins::read(file.get("pins"));
    let gone = if undo {
        Pins::read(file.get("unpin"))
    } else {
        Pins::default()
    };
    let lists = [
        (wanted.start, gone.start, &here.pins.start, "Start"),
        (
            wanted.taskbar,
            gone.taskbar,
            &here.pins.taskbar,
            "the taskbar",
        ),
    ];
    for (at, (wanted, gone, present, place)) in lists.into_iter().enumerate() {
        let (pin, unpin) = match at {
            0 => (&mut plan.pin.start, &mut plan.unpin.start),
            _ => (&mut plan.pin.taskbar, &mut plan.unpin.taskbar),
        };
        let called = |id: &str| here.apps.iter().find(|(known, _)| known == id);
        for id in wanted {
            if present.contains(&id) || pin.contains(&id) {
                continue;
            }
            match called(&id) {
                Some((_, name)) => {
                    plan.lines.push(Line {
                        name: format!("{name} on {place}"),
                        now: "Not pinned".into(),
                        then: "Pinned".into(),
                    });
                    pin.push(id);
                }
                None => plan.skipped.push(format!("{}: not installed", shown(&id))),
            }
        }
        for id in gone {
            if let Some((_, name)) = called(&id).filter(|_| present.contains(&id)) {
                plan.lines.push(Line {
                    name: format!("{name} on {place}"),
                    now: "Pinned".into(),
                    then: "Not pinned".into(),
                });
                unpin.push(id);
            }
        }
    }
}
