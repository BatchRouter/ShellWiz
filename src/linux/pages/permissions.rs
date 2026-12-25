//! The permission store of the portals, the boxes of Flatpak apps, and who is
//! recording according to PipeWire. Changes go through their own calls.
use super::Found;
use super::model::{self, App, Context, Kind, Permission, STORED, Use};
use crate::control;
use serde_json::Value as Json;
use std::{collections::BTreeMap, collections::HashMap, time::Duration};
use zbus::blocking::{Connection, connection::Builder};
use zbus::zvariant::OwnedValue;

const SERVICE: &str = "org.freedesktop.impl.portal.PermissionStore";
const PATH: &str = "/org/freedesktop/impl/portal/PermissionStore";
const LIMIT: Duration = Duration::from_secs(10);
const REFUSED: &str = "The system did not change this.";

type Table = HashMap<String, Vec<String>>;

fn bus() -> zbus::Result<Connection> {
    Builder::session()?
        .method_timeout(Duration::from_secs(2))
        .build()
}

/// The apps of one table. Empty when nothing was ever asked for, an error when
/// there is no store.
fn lookup(bus: &Connection, kind: Kind) -> zbus::Result<Table> {
    let Some(entry) = kind.table() else {
        return Ok(Table::new());
    };
    let answer = bus.call_method(Some(SERVICE), PATH, Some(SERVICE), "Lookup", &entry);
    match answer {
        Ok(reply) => Ok(reply.body().deserialize::<(Table, OwnedValue)>()?.0),
        Err(zbus::Error::MethodError(name, ..)) if name.as_str().ends_with("NotFound") => {
            Ok(Table::new())
        }
        Err(error) => Err(error),
    }
}

fn flatpak(arguments: &[&str]) -> Result<String, String> {
    control::run("flatpak", arguments, LIMIT)
}

/// What the app ships with and every file that changes it, in their order.
fn context(app: &str) -> Result<Context, String> {
    let mut context = Context::default();
    context.apply(&flatpak(&["info", "--show-metadata", app])?);
    for layer in [
        &["override", "--show"][..],
        &["override", "--show", app],
        &["override", "--user", "--show"],
        &["override", "--user", "--show", app],
    ] {
        context.apply(&flatpak(layer)?);
    }
    Ok(context)
}

/// Names that could be taken for options are left out.
fn boxed() -> Option<Vec<String>> {
    let listed = flatpak(&["list", "--app", "--columns=application"]).ok()?;
    let apps = listed.lines().map(str::trim);
    let apps = apps.filter(|app| !app.is_empty() && !app.starts_with('-'));
    Some(apps.map(str::to_owned).collect())
}

pub fn read() -> Found {
    let mut apps = BTreeMap::<String, App>::new();
    fn app<'a>(apps: &'a mut BTreeMap<String, App>, id: &str) -> &'a mut App {
        apps.entry(id.to_owned()).or_insert_with(|| App {
            id: id.to_owned(),
            ..App::default()
        })
    }
    let mut store = false;
    if let Ok(bus) = bus() {
        for kind in STORED {
            let Ok(table) = lookup(&bus, kind) else {
                continue;
            };
            store = true;
            // The empty name stands for all ordinary programs.
            for (id, values) in table.iter().filter(|(id, _)| !id.is_empty()) {
                let (on, detail) = model::stored(kind, values);
                let permissions = &mut app(&mut apps, id).permissions;
                permissions.push(Permission { kind, on, detail });
            }
        }
    }
    let boxed = boxed();
    for id in boxed.iter().flatten() {
        let Ok(context) = context(id) else { continue };
        let permissions = context.permissions();
        if !permissions.is_empty() || apps.contains_key(id) {
            let app = app(&mut apps, id);
            app.permissions.extend(permissions);
            app.escapes = context.escapes();
        }
    }
    Found {
        lists: store || boxed.is_some(),
        apps: apps.into_values().collect(),
    }
}

fn store(app: &str, kind: Kind, on: bool) -> zbus::Result<bool> {
    let bus = bus()?;
    let Some((table, id)) = kind.table() else {
        return Ok(false);
    };
    let old = lookup(&bus, kind)?.remove(app).unwrap_or_default();
    let values = model::store_values(kind, on, &old);
    let what = (table, true, id, app, values);
    bus.call_method(Some(SERVICE), PATH, Some(SERVICE), "SetPermission", &what)?;
    let now = lookup(&bus, kind)?.remove(app).unwrap_or_default();
    Ok(model::stored(kind, &now).0 == on)
}

/// Changes one switch and reads it back.
pub fn change(app: &str, kind: Kind, on: bool) -> Result<(), String> {
    let done = if kind.table().is_some() {
        store(app, kind, on).unwrap_or(false)
    } else {
        let arguments = context(app)?.change(app, kind, on);
        let arguments: Vec<_> = arguments.iter().map(String::as_str).collect();
        flatpak(&arguments).is_ok() && context(app)?.on(kind) == on
    };
    done.then_some(()).ok_or_else(|| REFUSED.to_owned())
}

/// `None` when nothing can say who records.
pub fn uses() -> Option<Vec<Use>> {
    let dump = control::run("pw-dump", &[], Duration::from_secs(3)).ok()?;
    let objects: Vec<Json> = serde_json::from_str(&dump).ok()?;
    Some(recording(&objects.iter().collect::<Vec<_>>()))
}

/// Whether a picture source is the screen rather than a camera.
fn casts(source: &Json) -> bool {
    ["node.name", "media.name"].into_iter().any(|name| {
        let name = source[name].as_str().unwrap_or_default().to_lowercase();
        ["screen", "portal", "desktop-capture"]
            .iter()
            .any(|word| name.contains(word))
    })
}

/// Streams that take their sound or picture from a microphone or camera. Those
/// that listen to what is played, such as a volume meter, do not count.
pub fn recording(objects: &[&Json]) -> Vec<Use> {
    let id = |object: &Json| object.get("id").and_then(Json::as_u64);
    let of = |kind: &str| {
        let kind = format!("PipeWire:Interface:{kind}");
        let all = objects.iter().copied();
        all.filter(move |object| object["type"].as_str() == Some(&kind))
    };
    let clients: HashMap<u64, &Json> = of("Client")
        .filter_map(|client| Some((id(client)?, &client["info"]["props"])))
        .collect();
    let nodes: HashMap<u64, &Json> = of("Node")
        .filter_map(|node| Some((id(node)?, &node["info"])))
        .collect();
    let mut found = Vec::<Use>::new();
    for link in of("Link") {
        let info = &link["info"];
        let end = |name: &str| nodes.get(&info[name].as_u64()?).copied();
        let (Some(from), Some(to)) = (end("output-node-id"), end("input-node-id")) else {
            continue;
        };
        let source = &from["props"];
        let class = source["media.class"].as_str().unwrap_or_default();
        // A program that offers a picture of its own, such as a screen cast.
        let offered = class == "Stream/Output/Video";
        if !(class.ends_with("/Source") || offered) || to["state"].as_str() != Some("running") {
            continue;
        }
        let props = &to["props"];
        let kind = match props["media.class"].as_str() {
            Some("Stream/Input/Audio") => Kind::Microphone,
            Some("Stream/Input/Video") if offered || casts(source) => Kind::Screen,
            Some("Stream/Input/Video") => Kind::Camera,
            _ => continue,
        };
        let client = props["client.id"]
            .as_u64()
            .and_then(|client| clients.get(&client).copied());
        let text = |name: &str| {
            let value = props[name].as_str();
            value.or_else(|| client?[name].as_str()).unwrap_or_default()
        };
        let name = [
            "application.name",
            "application.process.binary",
            "node.name",
        ]
        .into_iter()
        .map(text)
        .find(|name| !name.is_empty());
        let used = Use {
            kind,
            app: text("pipewire.access.portal.app_id").to_owned(),
            name: name.unwrap_or("A program").to_owned(),
        };
        if !found.contains(&used) {
            found.push(used);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const DUMP: &str = r#"[
      {"id":1,"type":"PipeWire:Interface:Client","info":{"props":{
        "application.name":"Chat","pipewire.access.portal.app_id":"org.example.Chat"}}},
      {"id":10,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Audio/Source"}}},
      {"id":11,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Audio/Sink"}}},
      {"id":12,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Video/Source"}}},
      {"id":20,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Stream/Input/Audio","client.id":1}}},
      {"id":21,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Stream/Input/Audio","application.name":"Meter"}}},
      {"id":22,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Stream/Input/Video","application.name":"Camera app"}}},
      {"id":23,"type":"PipeWire:Interface:Node","info":{"state":"idle","props":{"media.class":"Stream/Input/Audio","application.name":"Asleep"}}},
      {"id":30,"type":"PipeWire:Interface:Link","info":{"output-node-id":10,"input-node-id":20}},
      {"id":31,"type":"PipeWire:Interface:Link","info":{"output-node-id":10,"input-node-id":20}},
      {"id":32,"type":"PipeWire:Interface:Link","info":{"output-node-id":11,"input-node-id":21}},
      {"id":33,"type":"PipeWire:Interface:Link","info":{"output-node-id":12,"input-node-id":22}},
      {"id":34,"type":"PipeWire:Interface:Link","info":{"output-node-id":10,"input-node-id":23}},
      {"id":35,"type":"PipeWire:Interface:Link","info":{"output-node-id":99,"input-node-id":20}},
      {"id":13,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Video/Source","node.name":"xdg-desktop-portal-wlr"}}},
      {"id":24,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Stream/Input/Video","application.name":"Caller"}}},
      {"id":36,"type":"PipeWire:Interface:Link","info":{"output-node-id":13,"input-node-id":24}}
    ]"#;

    #[test]
    fn who_records_is_found() {
        let objects: Vec<Json> = serde_json::from_str(DUMP).unwrap();
        let found = recording(&objects.iter().collect::<Vec<_>>());
        let found: Vec<_> = found
            .iter()
            .map(|u| (u.kind, u.name.as_str(), u.app.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                (Kind::Microphone, "Chat", "org.example.Chat"),
                (Kind::Camera, "Camera app", ""),
                (Kind::Screen, "Caller", ""),
            ]
        );
        assert_eq!(recording(&[]), Vec::new());
    }
}
