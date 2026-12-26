//! What the keyring of the system keeps, over the service that every desktop
//! offers for it. Nothing of it goes into a log.
use crate::control;
use crate::pages::accounts::Secret;
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::Duration;
use zbus::{
    blocking::{Connection, Proxy},
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
};

const SERVICE: &str = "org.freedesktop.secrets";
const ROOT: &str = "/org/freedesktop/secrets";
const MAIN: &str = "org.freedesktop.Secret.Service";
const RING: &str = "org.freedesktop.Secret.Collection";
const ITEM: &str = "org.freedesktop.Secret.Item";
const PROMPT: &str = "org.freedesktop.Secret.Prompt";
/// More than anybody has. Each one is asked for alone.
const MOST: usize = 3000;
/// How long the system's own question may stay open.
const ANSWER: Duration = Duration::from_secs(180);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub place: OwnedObjectPath,
    pub name: String,
    /// Whose and for what, as far as the app that saved it says.
    pub about: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ring {
    pub place: OwnedObjectPath,
    pub name: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Kept {
    pub saved: Vec<Saved>,
    /// Those that have a password of their own that was not given yet.
    pub locked: Vec<Ring>,
}

fn sentence(error: &zbus::Error) -> String {
    if control::missing(error) {
        return "No program here keeps passwords for other apps.".into();
    }
    "The program that keeps the passwords did not answer.".into()
}

fn value<T: TryFrom<OwnedValue>>(values: &mut control::Properties, name: &str) -> Option<T> {
    T::try_from(values.remove(name)?).ok()
}

pub fn read() -> Result<Kept, String> {
    let bus = control::session_bus().map_err(|error| sentence(&error))?;
    let mut main =
        control::properties(&bus, SERVICE, ROOT, MAIN).map_err(|error| sentence(&error))?;
    let rings: Vec<OwnedObjectPath> = value(&mut main, "Collections").unwrap_or_default();
    let mut kept = Kept::default();
    for place in rings {
        let Ok(mut ring) = control::properties(&bus, SERVICE, &place, RING) else {
            continue;
        };
        let items: Vec<OwnedObjectPath> = value(&mut ring, "Items").unwrap_or_default();
        if value(&mut ring, "Locked").unwrap_or(false) {
            let name = value(&mut ring, "Label").unwrap_or_default();
            kept.locked.push(Ring { place, name });
            continue;
        }
        let room = MOST.saturating_sub(kept.saved.len());
        for place in items.into_iter().take(room) {
            // One that was removed meanwhile is no reason to hide the others.
            if let Ok(found) = control::properties(&bus, SERVICE, &place, ITEM) {
                kept.saved.push(saved(place, found));
            }
        }
    }
    kept.saved
        .sort_by_cached_key(|saved| (saved.name.to_lowercase(), saved.about.to_lowercase()));
    Ok(kept)
}

fn saved(place: OwnedObjectPath, mut found: control::Properties) -> Saved {
    let details: HashMap<String, String> = value(&mut found, "Attributes").unwrap_or_default();
    let name: String = value(&mut found, "Label").unwrap_or_default();
    let name = match name.trim() {
        "" => "Without a name".to_owned(),
        name => name.to_owned(),
    };
    Saved {
        about: about(&details, &name),
        name,
        place,
    }
}

/// `anna on mail.example`, from the names that apps commonly use.
fn about(details: &HashMap<String, String>, name: &str) -> String {
    let first = |names: &[&str]| {
        let mut found = names.iter().filter_map(|name| details.get(*name));
        found.find(|value| !value.trim().is_empty()).cloned()
    };
    let who = first(&["username_value", "username", "user", "account", "login"]);
    let place = first(&[
        "signon_realm",
        "server",
        "host",
        "hostname",
        "domain",
        "service",
        "url",
    ]);
    let place = place.filter(|place| place != name);
    match (who, place) {
        (Some(who), Some(place)) => format!("{who} on {place}"),
        (Some(one), None) | (None, Some(one)) => one,
        (None, None) => first(&["application", "app", "app_id"])
            .filter(|app| app != name)
            .unwrap_or_default(),
    }
}

/// Runs what the service still wants to ask, and says whether it was allowed.
fn answer(bus: &Connection, prompt: &ObjectPath<'_>) -> Result<bool, String> {
    if prompt.as_str() == "/" {
        return Ok(true);
    }
    let failed = |error: zbus::Error| sentence(&error);
    let proxy = Proxy::new(bus, SERVICE, prompt.to_owned(), PROMPT).map_err(failed)?;
    let mut done = proxy.receive_signal("Completed").map_err(failed)?;
    proxy
        .call_method("Prompt", &("",))
        .map_err(|error| sentence(&error))?;
    let (send, answered) = mpsc::channel();
    // The question can stay open for good, and this must not wait as long.
    std::thread::spawn(move || {
        let dismissed = done.next().and_then(|signal| {
            let (dismissed, _): (bool, OwnedValue) = signal.body().deserialize().ok()?;
            Some(dismissed)
        });
        let _ = send.send(dismissed);
    });
    match answered.recv_timeout(ANSWER) {
        Ok(Some(dismissed)) => Ok(!dismissed),
        _ => Err("Nobody answered the question of the system.".into()),
    }
}

/// Lets the system ask for the password of a locked keyring.
pub fn unlock(ring: &Ring) -> Result<(), String> {
    let bus = control::session_bus().map_err(|error| sentence(&error))?;
    let reply = bus
        .call_method(
            Some(SERVICE),
            ROOT,
            Some(MAIN),
            "Unlock",
            &(vec![&ring.place],),
        )
        .map_err(|error| sentence(&error))?;
    let body = reply.body();
    let (_, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) =
        body.deserialize().map_err(|error| sentence(&error))?;
    match answer(&bus, &prompt)? {
        true => Ok(()),
        false => Err("It stays locked.".into()),
    }
}

type Sealed = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

/// The secret itself. Text only, because others are keys that say nothing.
pub fn show(place: &OwnedObjectPath) -> Result<Secret, String> {
    let bus = control::session_bus().map_err(|error| sentence(&error))?;
    let ask = || -> zbus::Result<Vec<u8>> {
        let opened = bus.call_method(
            Some(SERVICE),
            ROOT,
            Some(MAIN),
            "OpenSession",
            &("plain", Value::from("")),
        )?;
        let (_, session): (OwnedValue, OwnedObjectPath) = opened.body().deserialize()?;
        let reply = bus.call_method(Some(SERVICE), place, Some(ITEM), "GetSecret", &(&session,))?;
        let ((_, _, secret, _),): (Sealed,) = reply.body().deserialize()?;
        let session_kind = Some("org.freedesktop.Secret.Session");
        let _ = bus.call_method(Some(SERVICE), &session, session_kind, "Close", &());
        Ok(secret)
    };
    let mut bytes = ask().map_err(|error| sentence(&error))?;
    let secret = readable(&bytes);
    bytes.fill(0);
    std::hint::black_box(&bytes);
    secret.ok_or_else(|| "This is a key that only its app can read.".into())
}

fn readable(bytes: &[u8]) -> Option<Secret> {
    let text = std::str::from_utf8(bytes).ok()?;
    let plain = !text.chars().any(|c| c.is_control() && c != '\n') && text.len() <= 1000;
    plain.then(|| {
        let mut secret = Secret::default();
        secret.buffer().push_str(text);
        secret
    })
}

pub fn remove(place: &OwnedObjectPath) -> Result<(), String> {
    let bus = control::session_bus().map_err(|error| sentence(&error))?;
    let reply = bus
        .call_method(Some(SERVICE), place, Some(ITEM), "Delete", &())
        .map_err(|error| sentence(&error))?;
    let prompt: OwnedObjectPath = reply
        .body()
        .deserialize()
        .map_err(|error| sentence(&error))?;
    match answer(&bus, &prompt)? {
        true => Ok(()),
        false => Err("Nothing was removed.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_and_where_come_from_what_the_app_wrote() {
        let said = |pairs: &[(&str, &str)], name: &str| {
            let pairs = pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()));
            about(&pairs.collect(), name)
        };
        let mail = [
            ("user", "anna"),
            ("server", "mail.example"),
            ("port", "993"),
        ];
        assert_eq!(said(&mail, "Mail"), "anna on mail.example");
        // What the name says already is not said twice.
        let web = [
            ("username_value", "anna"),
            ("signon_realm", "https://a.example/"),
        ];
        assert_eq!(said(&web, "https://a.example/"), "anna");
        assert_eq!(said(&[("application", "chat")], "Chat key"), "chat");
        assert_eq!(said(&[("user", " "), ("xdg:schema", "x")], "Other"), "");
    }

    #[test]
    fn only_text_is_shown() {
        assert_eq!(readable(b"p\xc3\xa5ss word").unwrap().text(), "påss word");
        assert!(readable(&[0xff, 0x00, 0x12]).is_none());
        assert!(readable(b"a\0b").is_none());
        assert!(readable(&[b'x'; 1001]).is_none());
    }
}
