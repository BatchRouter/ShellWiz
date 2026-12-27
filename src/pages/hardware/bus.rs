//! What the pages that talk to a service of the system share.
use std::sync::atomic::{AtomicU64, Ordering};
use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::{OwnedValue, Value};

use crate::control::Properties;

/// Whether someone offers the service, or the system can start it for us.
pub fn offered(service: &str) -> bool {
    crate::control::system_bus().is_ok_and(|bus| knows(&bus, service))
}

pub fn knows(bus: &Connection, service: &str) -> bool {
    let ask = |method: &str| {
        bus.call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            method,
            &(),
        )
        .and_then(|reply| reply.body().deserialize::<Vec<String>>())
        .is_ok_and(|names| names.iter().any(|name| name == service))
    };
    ask("ListNames") || ask("ListActivatableNames")
}

pub fn value<T>(values: &Properties, name: &str) -> Option<T>
where
    T: TryFrom<Value<'static>>,
{
    let value: &OwnedValue = values.get(name)?;
    let value: &Value<'static> = value;
    T::try_from(value.try_clone().ok()?).ok()
}

pub fn text(values: &Properties, name: &str) -> String {
    value(values, name).unwrap_or_default()
}

/// Counts up whenever the service says something, from the first call on.
pub struct Changes {
    count: AtomicU64,
    started: std::sync::Once,
}

impl Changes {
    pub const fn new() -> Self {
        Self {
            count: AtomicU64::new(0),
            started: std::sync::Once::new(),
        }
    }

    pub fn count(&self) -> u64 {
        self.count.load(Ordering::Relaxed)
    }

    pub fn watch(&'static self, service: &'static str) {
        self.watch_on(service, Connection::system);
    }

    pub fn watch_on(
        &'static self,
        service: &'static str,
        connect: fn() -> zbus::Result<Connection>,
    ) {
        self.started.call_once(|| {
            std::thread::spawn(move || -> zbus::Result<()> {
                let bus = connect()?;
                let rule = zbus::MatchRule::builder()
                    .msg_type(zbus::message::Type::Signal)
                    .sender(service)?
                    .build();
                for _ in MessageIterator::for_match_rule(rule, &bus, None)?.flatten() {
                    self.count.fetch_add(1, Ordering::Relaxed);
                    crate::native::wake();
                }
                Ok(())
            });
        });
    }
}
