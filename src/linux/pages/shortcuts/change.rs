//! Writing changed shortcuts to the desktop.

use super::*;

#[derive(Clone, Debug)]
pub enum Change {
    /// Gives a combination to one action, after taking it from others.
    Add {
        to: Place,
        key: String,
        take: Vec<Place>,
    },
    Remove {
        from: Place,
        key: String,
    },
    /// Back to what the desktop came with.
    Reset {
        to: Place,
        take: Vec<Place>,
    },
    ResetAll(Vec<Place>),
    /// Adds an own shortcut when there is no id.
    Save {
        id: Option<String>,
        name: String,
        command: String,
    },
    Delete(String),
}

const UNSAVED: &str = "The desktop did not save that change.";

/// The value as `gsettings` prints it. The shared helper trims quotes, which
/// would spoil a name that has some.
fn stored(place: &Place) -> Result<String, String> {
    let arguments = ["get", &place.schema, &place.key];
    control::run("gsettings", &arguments, LIMIT)
        .map(|value| value.trim().to_owned())
        .map_err(|_| UNREADABLE.into())
}

fn write(place: &Place, value: &str) -> Result<(), String> {
    control::set(&place.schema, &place.key, value).map_err(|_| UNSAVED)?;
    (control::strings(value) == control::strings(&stored(place)?))
        .then_some(())
        .ok_or_else(|| UNSAVED.into())
}

/// The keys of a place now, and whether it holds a list.
fn read(place: &Place) -> Result<(Vec<String>, bool), String> {
    let value = stored(place)?;
    Ok((keys_in(&value), is_list(&value)))
}

/// Writes each place in turn. When one fails, the earlier ones get their old keys.
fn write_all(changes: &[(Place, Vec<String>)]) -> Result<(), String> {
    let mut done: Vec<(&Place, String)> = Vec::new();
    for (place, keys) in changes {
        let result = read(place).and_then(|(old, list)| {
            let value = |keys: &[String]| {
                if list {
                    control::list(keys)
                } else {
                    control::text(keys.first().map_or("", String::as_str))
                }
            };
            done.push((place, value(&old)));
            write(place, &value(keys))
        });
        if let Err(error) = result {
            for (place, old) in done.iter().rev() {
                let _ = write(place, old);
            }
            return Err(error);
        }
    }
    Ok(())
}

/// Tells the desktop to read the own shortcuts again.
fn touch(flavor: &Flavor) -> Result<(), String> {
    if flavor.full_paths {
        return Ok(());
    }
    let mut items = custom_items(flavor)?;
    match items.iter().position(|item| item == DUMMY) {
        Some(at) => {
            items.remove(at);
        }
        None => items.push(DUMMY.into()),
    }
    save_list(flavor, &items)
}

fn save_list(flavor: &Flavor, items: &[String]) -> Result<(), String> {
    let place = Place {
        schema: flavor.list.0.into(),
        key: flavor.list.1.into(),
    };
    write(&place, &control::list(items))
}

fn reset_own(schema: &str) {
    for key in ["name", "command", "binding"] {
        let _ = control::reset(schema, key);
    }
}

/// Carries out a change. The page reads everything again afterwards.
pub fn apply(change: Change) -> Result<Option<Place>, String> {
    let flavor = flavor().ok_or(UNREADABLE)?;
    let without = |place: Place, key: &str| -> Result<(Place, Vec<String>), String> {
        let (mut keys, _) = read(&place)?;
        keys.retain(|used| !same(used, key));
        Ok((place, keys))
    };
    let own = |places: &[Place]| places.iter().any(|place| place.schema.contains(':'));
    match change {
        Change::Add { to, key, take } => {
            let touched = own(&take) || to.schema.contains(':');
            let mut changes = take
                .into_iter()
                .map(|place| without(place, &key))
                .collect::<Result<Vec<_>, _>>()?;
            let (mut keys, list) = read(&to)?;
            if !list {
                keys.clear();
            }
            keys.retain(|used| !same(used, &key));
            keys.push(key);
            changes.push((to, keys));
            write_all(&changes)?;
            if touched {
                touch(flavor)?;
            }
        }
        Change::Remove { from, key } => {
            let touched = from.schema.contains(':');
            write_all(&[without(from, &key)?])?;
            if touched {
                touch(flavor)?;
            }
        }
        Change::Reset { to, take } => {
            let defaults = listing(&to.schema, true).map_err(|_| UNREADABLE)?;
            let keys = parse_listing(&defaults)
                .into_iter()
                .find_map(|(key, value)| (key == to.key).then(|| keys_in(value)))
                .ok_or(UNREADABLE)?;
            let (mut old, mut changes) = (Vec::new(), Vec::new());
            for place in &take {
                let (mut left, _) = read(place)?;
                old.push((place.clone(), left.clone()));
                left.retain(|used| !keys.iter().any(|key| same(used, key)));
                changes.push((place.clone(), left));
            }
            write_all(&changes)?;
            if control::reset(&to.schema, &to.key).is_err() {
                let _ = write_all(&old);
                return Err(UNSAVED.into());
            }
            if own(&take) {
                touch(flavor)?;
            }
        }
        Change::ResetAll(places) => {
            let failed = places
                .iter()
                .filter(|place| control::reset(&place.schema, &place.key).is_err())
                .count();
            if failed > 0 {
                return Err(format!("{failed} shortcuts could not be put back."));
            }
        }
        Change::Save { id, name, command } => return save(flavor, id, &name, &command).map(Some),
        Change::Delete(id) => {
            let mut items = custom_items(flavor)?;
            items.retain(|item| item != DUMMY && flavor.id_of(item) != id);
            save_list(flavor, &items)?;
            reset_own(&flavor.custom_at(&id));
        }
    }
    Ok(None)
}

fn save(flavor: &Flavor, id: Option<String>, name: &str, command: &str) -> Result<Place, String> {
    let items = custom_items(flavor)?;
    let new = id.is_none();
    let id = id.unwrap_or_else(|| {
        let used: Vec<_> = items.iter().map(|item| flavor.id_of(item)).collect();
        next_custom(&used)
    });
    let schema = flavor.custom_at(&id);
    let place = |key: &str| Place {
        schema: schema.clone(),
        key: key.into(),
    };
    let written = (|| {
        if new {
            // An earlier shortcut with this number may have left keys behind.
            reset_own(&schema);
        }
        write(&place("name"), &control::text(name))?;
        write(&place("command"), &control::text(command))?;
        if new {
            let mut items = items.clone();
            items.push(flavor.item(&id));
            save_list(flavor, &items)
        } else {
            touch(flavor)
        }
    })();
    if written.is_err() && new {
        reset_own(&schema);
    }
    written.map(|()| place("binding"))
}
