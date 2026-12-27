//! The calendars that the system keeps for the person, also those of online
//! accounts. They are only read, and nothing of them goes into a log.
use std::{collections::HashMap, time::Duration};
use zbus::{
    blocking::{Connection, connection::Builder, fdo::DBusProxy},
    zvariant::{OwnedObjectPath, OwnedValue},
};

const SOURCES: &str = "org.gnome.evolution.dataserver.Sources5";
const MANAGER: &str = "/org/gnome/evolution/dataserver/SourceManager";
const SOURCE: &str = "org.gnome.evolution.dataserver.Source";
const CALENDARS: &str = "org.gnome.evolution.dataserver.Calendar8";
const FACTORY: &str = "/org/gnome/evolution/dataserver/CalendarFactory";
const WAIT: Duration = Duration::from_secs(8);
/// Room around the days, so that a time that was moved away is known too.
const AROUND: i64 = 32;

/// The color of a calendar and its events as written.
pub type Calendar = (Option<[u8; 3]>, Vec<String>);

/// One calendar as the list of sources says it.
#[derive(Default, Debug, PartialEq)]
struct Source {
    enabled: bool,
    parent: String,
    calendar: bool,
    color: Option<[u8; 3]>,
}

fn color(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#')?;
    // Some write two digits for each color and some four.
    let width = match digits.len() {
        6 => 2,
        12 => 4,
        _ => return None,
    };
    let part = |at: usize| u8::from_str_radix(digits.get(at * width..at * width + 2)?, 16).ok();
    Some([part(0)?, part(1)?, part(2)?])
}

/// The key file that describes a source.
fn source(data: &str) -> Source {
    let mut found = Source {
        enabled: true,
        ..Source::default()
    };
    let (mut group, mut hidden) = ("", false);
    for line in data.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[') {
            group = name.trim_end_matches(']');
            found.calendar |= group == "Calendar";
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match (group, key) {
            ("Data Source", "Enabled") => found.enabled = value != "false",
            ("Data Source", "Parent") => found.parent = value.to_owned(),
            // Turned off in the calendar app.
            ("Calendar", "Selected") => hidden = value == "false",
            ("Calendar", "Color") => found.color = color(value),
            _ => {}
        }
    }
    found.calendar &= !hidden;
    found
}

/// The calendars to show: on, and not under an account that is off.
fn shown(sources: &HashMap<String, Source>) -> Vec<(&str, Option<[u8; 3]>)> {
    let mut found: Vec<_> = sources
        .iter()
        .filter(|(_, source)| {
            let parent = sources.get(&source.parent);
            source.calendar && source.enabled && parent.is_none_or(|parent| parent.enabled)
        })
        .map(|(uid, source)| (uid.as_str(), source.color))
        .collect();
    found.sort_unstable_by_key(|(uid, _)| *uid);
    found
}

type Managed = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

fn sources(bus: &Connection) -> zbus::Result<HashMap<String, Source>> {
    let manager = "org.freedesktop.DBus.ObjectManager";
    let reply = bus.call_method(
        Some(SOURCES),
        MANAGER,
        Some(manager),
        "GetManagedObjects",
        &(),
    )?;
    let objects: Managed = reply.body().deserialize()?;
    let text = |properties: &HashMap<String, OwnedValue>, name: &str| {
        let value = properties.get(name)?;
        value.downcast_ref::<&str>().ok().map(str::to_owned)
    };
    Ok(objects
        .values()
        .filter_map(|interfaces| {
            let properties = interfaces.get(SOURCE)?;
            let data = text(properties, "Data")?;
            Some((text(properties, "UID")?, source(&data)))
        })
        .collect())
}

fn objects(bus: &Connection, uid: &str, query: &str) -> zbus::Result<Vec<String>> {
    let factory = "org.gnome.evolution.dataserver.CalendarFactory";
    let opened = bus.call_method(
        Some(CALENDARS),
        FACTORY,
        Some(factory),
        "OpenCalendar",
        &(uid,),
    )?;
    let (path, name): (String, String) = opened.body().deserialize()?;
    let calendar = "org.gnome.evolution.dataserver.Calendar";
    let call = |method: &str| {
        bus.call_method(
            Some(name.as_str()),
            path.as_str(),
            Some(calendar),
            method,
            &(),
        )
    };
    call("Open")?;
    let found = bus
        .call_method(
            Some(name.as_str()),
            path.as_str(),
            Some(calendar),
            "GetObjectList",
            &(query,),
        )
        .and_then(|reply| reply.body().deserialize::<Vec<String>>());
    let _ = call("Close");
    found
}

fn stamp(day: i64) -> String {
    let (year, month, of_month) = crate::civil::date(day);
    format!("{year:04}{month:02}{of_month:02}T000000Z")
}

/// Whether the service is there, running or ready to be started.
fn installed(bus: &Connection) -> zbus::Result<bool> {
    let proxy = DBusProxy::new(bus)?;
    let name = SOURCES.try_into()?;
    Ok(proxy.name_has_owner(name)?
        || proxy
            .list_activatable_names()?
            .iter()
            .any(|known| known.as_str() == SOURCES))
}

/// The events near the days, or `None` without the service.
pub fn read(first: i64, to: i64) -> Option<(Vec<Calendar>, Option<&'static str>)> {
    let bus = Builder::session().ok()?.method_timeout(WAIT).build().ok()?;
    if !installed(&bus).unwrap_or(false) {
        return None;
    }
    let problem = Some("Some calendars could not be read.");
    let Ok(sources) = sources(&bus) else {
        return Some((Vec::new(), problem));
    };
    let query = format!(
        "(occur-in-time-range? (make-time \"{}\") (make-time \"{}\"))",
        stamp(first - AROUND),
        stamp(to + AROUND)
    );
    let mut calendars = Vec::new();
    let mut failed = None;
    for (uid, color) in shown(&sources) {
        match objects(&bus, uid, &query) {
            Ok(found) => calendars.push((color, found)),
            Err(_) => failed = problem,
        }
    }
    Some((calendars, failed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_calendars_that_are_on_are_read() {
        let calendar = |extra: &str| {
            source(&format!(
                "[Data Source]\nDisplayName=x\nParent=account\n{extra}\n[Calendar]\n\
                 BackendName=local\nColor=#62a0ea\nSelected=true\n"
            ))
        };
        let on = calendar("Enabled=true");
        assert_eq!(on.color, Some([0x62, 0xa0, 0xea]));
        assert!(on.calendar && on.enabled);
        assert!(!calendar("Enabled=false").enabled);
        let book = source("[Data Source]\n[Address Book]\n");
        assert!(!book.calendar);
        let hidden = source("[Data Source]\n[Calendar]\nSelected=false\n");
        assert!(!hidden.calendar);
        let account = source("[Data Source]\nEnabled=false\n");
        let mut all = HashMap::from([("cal".to_owned(), on), ("book".to_owned(), book)]);
        assert_eq!(shown(&all).len(), 1);
        all.insert("account".into(), account);
        assert!(shown(&all).is_empty());
        assert_eq!(color("#ffff00008080"), Some([255, 0, 128]));
        assert_eq!(color("red"), None);
        assert_eq!(color("#éééééé"), None);
        assert_eq!(stamp(0), "19700101T000000Z");
    }
}
