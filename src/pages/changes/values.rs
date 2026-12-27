//! The value of one row of the tables: to compare, to show, to check what a
//! file holds, and to set it back.
use super::native::Write;
use crate::pages::options::{
    native::{COMMAND, CORNERS, Change, Corner, Font, GESTURES, Gesture, Kind, Page, Row},
    written,
};
use serde_json::{Value, json};
use std::path::Path;

/// Which row a file means. It is only ever compared with these.
pub fn id(row: &Row) -> String {
    let (schema, key, _) = row.id();
    match row.kind {
        Kind::Corner(index) => format!("{schema} {key} {index}"),
        Kind::Members(names) => format!("{schema} {key} {}", names.join(",")),
        _ => format!("{schema} {key}"),
    }
}

/// The keys of a choice that is kept in several.
fn together(row: &Row) -> Vec<&'static str> {
    match row.kind {
        Kind::Together(choices) => choices
            .first()
            .map(|(_, keys)| keys.iter().map(|key| key.0).collect())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// What the row is set to. `None` for rows that hold nothing.
pub fn value(page: &Page, row: &Row) -> Option<Value> {
    let text = page.text_of(row, row.key);
    Some(match row.kind {
        Kind::Button(_) | Kind::DoubleClick => return None,
        Kind::Switch => json!(text? == "true"),
        Kind::Number(_) | Kind::Time => json!(text?.parse::<f64>().ok()?),
        Kind::Choice(_) | Kind::Font | Kind::Gesture => json!(text?),
        Kind::Members(names) => {
            text?;
            json!(page.has_all(row, names))
        }
        Kind::Together(_) => {
            let values: Option<Vec<_>> = together(row)
                .into_iter()
                .map(|key| page.text_of(row, key))
                .collect();
            json!(values?.join(","))
        }
        Kind::Sound(switch) => {
            let file = text?;
            match switch {
                Some(key) => json!({"on": page.text_of(row, key)? == "true", "file": file}),
                None => json!({ "file": file }),
            }
        }
        Kind::Corner(index) => {
            text?;
            let corner = page.corner(row, index);
            json!(format!("{}:{}:{}", corner.action, corner.on, corner.delay))
        }
    })
}

pub fn same(one: &Value, other: &Value) -> bool {
    match (one.as_f64(), other.as_f64()) {
        (Some(one), Some(other)) => (one - other).abs() < 1e-6,
        _ => one == other,
    }
}

/// What a file may hold for this row. Nothing for a command or a file of the
/// person's own, and nothing for a value the page does not offer.
pub fn portable(page: &Page, row: &Row) -> Option<Value> {
    let found = value(page, row)?;
    let found = match row.kind {
        // Only whether it plays travels, never which file.
        Kind::Sound(Some(_)) => found.get("on")?.clone(),
        Kind::Sound(None) => return None,
        _ => found,
    };
    allowed(page, row, &found).then_some(found)
}

fn corner(text: &str) -> Option<Corner> {
    let mut parts = text.splitn(3, ':');
    let action = parts.next()?;
    let on = parts.next()?.parse().ok()?;
    let delay = parts
        .next()?
        .parse()
        .ok()
        .filter(|delay| *delay <= 10_000)?;
    CORNERS.iter().any(|(id, _)| *id == action).then(|| Corner {
        action: action.to_owned(),
        on,
        delay,
    })
}

fn font(text: &str) -> bool {
    let font = Font::parse(text);
    text.len() <= 100
        && !text.contains(|c: char| c.is_control() || c == '/' || c == '\\')
        && !font.family.is_empty()
        && !font.family.starts_with('-')
        && (6. ..=48.).contains(&font.size)
}

fn gesture(text: &str) -> bool {
    let gesture = Gesture::parse(text);
    gesture.stored() == text
        && gesture.action != COMMAND
        && GESTURES.iter().any(|(id, _)| *id == gesture.action)
        && gesture.extra.chars().all(|c| c.is_ascii_digit())
}

fn allowed(page: &Page, row: &Row, value: &Value) -> bool {
    let text = value.as_str();
    match row.kind {
        Kind::Switch | Kind::Members(_) | Kind::Sound(Some(_)) => value.is_boolean(),
        Kind::Number(number) => value
            .as_f64()
            .is_some_and(|value| (number.min - 1e-6..=number.max + 1e-6).contains(&value)),
        Kind::Time => value
            .as_f64()
            .is_some_and(|hours| (0. ..24.).contains(&hours)),
        Kind::Choice(choices) => text
            .is_some_and(|text| page.can(text) && choices.iter().any(|(value, _)| *value == text)),
        Kind::Together(choices) => text.is_some_and(|text| {
            choices.iter().any(|(_, keys)| {
                let values: Vec<_> = keys.iter().map(|key| key.1).collect();
                values.join(",") == text
            })
        }),
        Kind::Font => text.is_some_and(font),
        Kind::Corner(_) => text.is_some_and(|text| corner(text).is_some()),
        Kind::Gesture => text.is_some_and(gesture),
        Kind::Sound(None) | Kind::DoubleClick | Kind::Button(_) => false,
    }
}

/// The changes that give the row this value. `None` when the value is not one
/// of the row's, or when the present one could not be brought back.
pub fn accept(page: &mut Page, row: &Row, value: &Value) -> Option<Vec<Change>> {
    if !allowed(page, row, value) {
        return None;
    }
    portable(page, row)?;
    let one = |change: Option<Change>| change.map(|change| vec![change]);
    let text = value.as_str();
    match row.kind {
        Kind::Switch => one(page.change(row, row.key, &value.as_bool()?.to_string())),
        Kind::Sound(Some(key)) => one(page.change(row, key, &value.as_bool()?.to_string())),
        Kind::Number(_) | Kind::Time => one(page.change(row, row.key, &written(value.as_f64()?))),
        Kind::Choice(_) | Kind::Font | Kind::Gesture => one(page.change(row, row.key, text?)),
        Kind::Members(names) => one(page.set_members(row, names, value.as_bool()?)),
        Kind::Together(choices) => {
            let (_, keys) = choices.iter().find(|(_, keys)| {
                let values: Vec<_> = keys.iter().map(|key| key.1).collect();
                Some(values.join(",").as_str()) == text
            })?;
            keys.iter()
                .map(|(key, value)| page.change(row, key, value))
                .collect()
        }
        Kind::Corner(index) => one(page.set_corner(row, index, &corner(text?)?)),
        Kind::Sound(None) | Kind::DoubleClick | Kind::Button(_) => None,
    }
}

/// What sets the row back to what the desktop came with, and only that row.
pub fn back(now: &mut Page, first: &Page, row: &Row) -> Vec<Write> {
    let reset = |key| Write::Reset(row.schema(), key);
    let set = |change: Option<Change>| change.map(Write::Set).into_iter().collect();
    match row.kind {
        // Four rows share one list, so only its own place is written.
        Kind::Corner(index) => set(now.set_corner(row, index, &first.corner(row, index))),
        // Others add their own names to the list.
        Kind::Members(names) => set(now.set_members(row, names, first.has_all(row, names))),
        _ if row.schema() == "timer" => set(first
            .text_of(row, row.key)
            .and_then(|seconds| now.change(row, row.key, &seconds))),
        Kind::Together(_) => together(row).into_iter().map(reset).collect(),
        Kind::Sound(Some(switch)) => vec![reset(switch), reset(row.key)],
        _ => vec![reset(row.key)],
    }
}

/// The value as a person reads it.
pub fn words(row: &Row, value: &Value) -> String {
    let on = |value: bool| if value { "On" } else { "Off" }.to_owned();
    let text = value.as_str().unwrap_or_default();
    let named = |names: &[(&str, &str)], wanted: &str| {
        names
            .iter()
            .find(|(value, _)| *value == wanted)
            .map(|(_, name)| (*name).to_owned())
    };
    let or_text = |name: Option<String>| name.unwrap_or_else(|| text.to_owned());
    match row.kind {
        Kind::Switch => on(value == &json!(true)),
        Kind::Members(_) => if value == &json!(true) { "Yes" } else { "No" }.to_owned(),
        Kind::Number(number) => {
            let shown = value.as_f64().unwrap_or_default() * number.factor;
            format!("{}{}", written(shown), number.unit)
        }
        Kind::Time => {
            let minutes = (value.as_f64().unwrap_or_default() * 60.).round() as u32;
            format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
        }
        Kind::Choice(choices) => or_text(named(choices, text)),
        Kind::Together(choices) => or_text(choices.iter().find_map(|(name, keys)| {
            let values: Vec<_> = keys.iter().map(|key| key.1).collect();
            (values.join(",") == text).then(|| (*name).to_owned())
        })),
        Kind::Sound(_) => {
            let file = value
                .get("file")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let name = Path::new(file).file_stem();
            let name = name.map_or_else(|| "no sound".into(), |name| name.to_string_lossy());
            match value.get("on") {
                Some(switch) => format!("{}, {name}", on(switch == &json!(true))),
                None => name.into_owned(),
            }
        }
        Kind::Corner(_) => match corner(text) {
            Some(corner) if corner.on => or_text(named(CORNERS, &corner.action)),
            Some(_) => "Off".into(),
            None => "A command".into(),
        },
        Kind::Gesture => {
            let action = Gesture::parse(text).action;
            named(GESTURES, &action).unwrap_or_else(|| "Something else".into())
        }
        Kind::Font | Kind::DoubleClick | Kind::Button(_) => text.to_owned(),
    }
}
