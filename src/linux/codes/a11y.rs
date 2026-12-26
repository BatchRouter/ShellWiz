//! Asks the accessibility service whether a password field has the keyboard.

use std::time::{Duration, Instant};
use zbus::{
    blocking::{Connection, connection::Builder},
    zvariant::OwnedObjectPath,
};

/// A large page has too many parts to look at all of them.
const MOST: usize = 3000;
const PATIENCE: Duration = Duration::from_millis(400);
const ACTIVE: u32 = 1;
const FOCUSED: u32 = 12;
const SHOWING: u32 = 25;
const PASSWORD_TEXT: u32 = 40;
const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";

type Node = (String, OwnedObjectPath);

/// `None` when nothing says what has the keyboard.
pub fn password(pid: u32) -> Option<bool> {
    let session = Connection::session().ok()?;
    let reply = session
        .call_method(
            Some("org.a11y.Bus"),
            "/org/a11y/bus",
            Some("org.a11y.Bus"),
            "GetAddress",
            &(),
        )
        .ok()?;
    let address: String = reply.body().deserialize().ok()?;
    let bus = Builder::address(address.as_str())
        .ok()?
        .method_timeout(PATIENCE)
        .build()
        .ok()?;
    let until = Instant::now() + PATIENCE;
    let root = OwnedObjectPath::try_from("/org/a11y/atspi/accessible/root").ok()?;
    let apps = children(&bus, &("org.a11y.atspi.Registry".into(), root))?;
    let mut left: Vec<Node> = apps
        .into_iter()
        .filter(|app| process(&bus, &app.0) == Some(pid))
        .collect();
    let mut seen = 0;
    while let Some(node) = left.pop() {
        seen += 1;
        if seen > MOST || Instant::now() > until {
            return None;
        }
        let states = states(&bus, &node).unwrap_or_default();
        if has(&states, FOCUSED) {
            return Some(role(&bus, &node)? == PASSWORD_TEXT);
        }
        // An app itself has no states. Parts that are not shown cannot have the
        // keyboard.
        if !states.iter().all(|word| *word == 0) && !has(&states, SHOWING) {
            continue;
        }
        let mut inside = children(&bus, &node).unwrap_or_default();
        // The window in use is looked at first.
        inside.sort_by_cached_key(|one| {
            seen == 1 && self::states(&bus, one).is_some_and(|states| has(&states, ACTIVE))
        });
        left.append(&mut inside);
    }
    None
}

fn has(states: &[u32], bit: u32) -> bool {
    let word = states.get((bit / 32) as usize);
    word.is_some_and(|word| word & (1 << (bit % 32)) != 0)
}

fn role(bus: &Connection, node: &Node) -> Option<u32> {
    let (name, path) = node;
    let reply = bus.call_method(Some(name.as_str()), path, Some(ACCESSIBLE), "GetRole", &());
    reply.ok()?.body().deserialize().ok()
}

fn children(bus: &Connection, node: &Node) -> Option<Vec<Node>> {
    let (name, path) = node;
    let reply = bus.call_method(
        Some(name.as_str()),
        path,
        Some(ACCESSIBLE),
        "GetChildren",
        &(),
    );
    reply.ok()?.body().deserialize().ok()
}

fn states(bus: &Connection, node: &Node) -> Option<Vec<u32>> {
    let (name, path) = node;
    let reply = bus.call_method(Some(name.as_str()), path, Some(ACCESSIBLE), "GetState", &());
    reply.ok()?.body().deserialize().ok()
}

fn process(bus: &Connection, name: &str) -> Option<u32> {
    let reply = bus.call_method(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        Some("org.freedesktop.DBus"),
        "GetConnectionUnixProcessID",
        &name,
    );
    reply.ok()?.body().deserialize().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_are_bits_in_words() {
        assert!(has(&[1 << FOCUSED | 1 << SHOWING, 0], FOCUSED));
        assert!(!has(&[1 << SHOWING], FOCUSED));
        assert!(has(&[0, 1], 32));
        assert!(!has(&[], ACTIVE));
    }
}
