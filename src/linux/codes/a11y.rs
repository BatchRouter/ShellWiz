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
    let own: Vec<Node> = apps
        .into_iter()
        .filter(|app| process(&bus, &app.0) == Some(pid))
        .collect();
    let mut seen = 0;
    search(own, |node: &Node| {
        seen += 1;
        if seen > MOST || Instant::now() > until {
            return Part::TooMany;
        }
        let states = states(&bus, node).unwrap_or_default();
        if has(&states, FOCUSED) {
            // A field that does not say what it is counts as a secret one.
            let secret = role(&bus, node).is_none_or(|role| role == PASSWORD_TEXT);
            let inside = children(&bus, node).unwrap_or_default();
            return Part::Focused(secret, inside);
        }
        // An app itself has no states. Parts that are not shown cannot have the
        // keyboard.
        if !states.iter().all(|word| *word == 0) && !has(&states, SHOWING) {
            return Part::Other(Vec::new());
        }
        let mut inside = children(&bus, node).unwrap_or_default();
        // The window in use is looked at first.
        inside.sort_by_cached_key(|one| {
            seen == 1 && self::states(&bus, one).is_some_and(|states| has(&states, ACTIVE))
        });
        Part::Other(inside)
    })
}

/// What one part of a window says, with the parts inside it.
enum Part<T> {
    /// It has the keyboard. Whether it is secret.
    Focused(bool, Vec<T>),
    Other(Vec<T>),
    /// There is no time to look further.
    TooMany,
}

/// Looks for the part with the keyboard. A part that has it can hold the one
/// that is typed in, so the search goes on inside it. An app that answers and is
/// not searched to the end may hold a password field, which counts as one.
fn search<T>(mut left: Vec<T>, mut look: impl FnMut(&T) -> Part<T>) -> Option<bool> {
    let mut plain = false;
    while let Some(node) = left.pop() {
        match look(&node) {
            Part::Focused(true, _) => return Some(true),
            Part::Focused(false, inside) => {
                plain = true;
                left = inside;
            }
            Part::Other(mut inside) => left.append(&mut inside),
            Part::TooMany => return Some(!plain),
        }
    }
    plain.then_some(false)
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
    fn the_part_that_is_typed_in_decides() {
        // Each part is what it says and the numbers of the parts inside.
        let of = |parts: &[(Option<bool>, &[usize])]| {
            search(vec![0], |at: &usize| match parts.get(*at) {
                Some((Some(secret), inside)) => Part::Focused(*secret, inside.to_vec()),
                Some((None, inside)) => Part::Other(inside.to_vec()),
                None => Part::TooMany,
            })
        };
        assert_eq!(of(&[(None, &[1]), (Some(true), &[])]), Some(true));
        assert_eq!(of(&[(None, &[1]), (Some(false), &[])]), Some(false));
        assert_eq!(of(&[(Some(false), &[1]), (Some(true), &[])]), Some(true));
        assert_eq!(of(&[(None, &[1]), (None, &[])]), None);
        assert_eq!(of(&[(None, &[7])]), Some(true), "cut off");
        assert_eq!(of(&[(Some(false), &[7])]), Some(false));
        assert_eq!(search(Vec::<usize>::new(), |_| Part::TooMany), None);
    }

    #[test]
    fn states_are_bits_in_words() {
        assert!(has(&[1 << FOCUSED | 1 << SHOWING, 0], FOCUSED));
        assert!(!has(&[1 << SHOWING], FOCUSED));
        assert!(has(&[0, 1], 32));
        assert!(!has(&[], ACTIVE));
    }
}
