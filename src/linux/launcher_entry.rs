//! Listens on the session bus for what apps report about their icon, for music
//! players that come, and for names that leave.
use super::{Field, GAP, LATEST, SHOWN, lock, publish_each};
use eframe::egui;
use std::{
    collections::HashMap,
    sync::{
        Arc,
        mpsc::{self, SyncSender},
    },
    time::Duration,
};
use zbus::{
    MatchRule,
    blocking::{Connection, MessageIterator, connection::Builder, fdo::DBusProxy},
    message::{Message, Type},
    zvariant::{OwnedValue, Value},
};

const ENTRY: &str = "com.canonical.Unity.LauncherEntry";
const BUS: &str = "org.freedesktop.DBus";
const PLAYER: &str = "org.mpris.MediaPlayer2";
const PATH: &str = "/org/mpris/MediaPlayer2";

pub(super) fn start(ctx: egui::Context) {
    let (wake, woken) = mpsc::sync_channel(1);
    let _ = std::thread::Builder::new()
        .name("icon-reports".into())
        .spawn(move || {
            if listen(&wake).is_err() {
                eprintln!("ShellWiz: counts on app icons are unavailable on this session bus.");
            }
        });
    let _ = std::thread::Builder::new()
        .name("icon-changes".into())
        .spawn(move || {
            publish_each(&woken, GAP, || {
                let now = lock(&LATEST).clone().unwrap_or_default();
                *lock(&SHOWN) = Some(Arc::new(now));
                ctx.request_repaint_of(egui::ViewportId::ROOT);
            });
        });
}

fn listen(wake: &SyncSender<()>) -> zbus::Result<()> {
    let connection = Builder::session()?
        .method_timeout(Duration::from_secs(2))
        .build()?;
    let messages = MessageIterator::from(&connection);
    let bus = DBusProxy::new(&connection)?;
    let signals = || MatchRule::builder().msg_type(Type::Signal);
    bus.add_match_rule(signals().interface(ENTRY)?.member("Update")?.build())?;
    bus.add_match_rule(signals().sender(BUS)?.member("NameOwnerChanged")?.build())?;
    let names = bus.list_names()?;
    for name in names.iter().filter(|name| is_player(name.as_str())) {
        player(&connection, name.as_str(), wake);
    }
    for message in messages.flatten() {
        if message.message_type() == Type::Signal {
            heard(&connection, &message, wake);
        }
    }
    Ok(())
}

fn is_player(name: &str) -> bool {
    name.strip_prefix(PLAYER)
        .is_some_and(|rest| rest.starts_with('.'))
}

fn changed(wake: &SyncSender<()>) {
    // A full channel means that the change is on its way already.
    let _ = wake.try_send(());
}

fn player(connection: &Connection, name: &str, wake: &SyncSender<()>) {
    let desktop: Option<String> = connection
        .call_method(
            Some(name),
            PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(PLAYER, "DesktopEntry"),
        )
        .ok()
        .and_then(|reply| reply.body().deserialize::<OwnedValue>().ok())
        .and_then(|value| value.downcast_ref::<String>().ok());
    if let Some(desktop) = desktop {
        lock(&LATEST).get_or_insert_default().player(name, &desktop);
        changed(wake);
    }
}

fn heard(connection: &Connection, message: &Message, wake: &SyncSender<()>) {
    let header = message.header();
    let (Some(interface), Some(member)) = (header.interface(), header.member()) else {
        return;
    };
    let sender = header.sender().map(|s| s.as_str()).unwrap_or_default();
    match (interface.as_str(), member.as_str()) {
        (ENTRY, "Update") => {
            let body = message.body();
            let Ok((uri, values)) = body.deserialize::<(String, HashMap<String, OwnedValue>)>()
            else {
                return;
            };
            lock(&LATEST)
                .get_or_insert_default()
                .report(sender, &uri, &fields(&values));
            changed(wake);
        }
        // Only the bus itself may say who has come and gone.
        (BUS, "NameOwnerChanged") if sender == BUS => {
            let Ok((name, _, owner)) = message.body().deserialize::<(String, String, String)>()
            else {
                return;
            };
            if owner.is_empty() {
                if lock(&LATEST).get_or_insert_default().left(&name) {
                    changed(wake);
                }
            } else if is_player(&name) {
                player(connection, &name, wake);
            }
        }
        _ => {}
    }
}

/// Values of the wrong type are left out.
fn fields(values: &HashMap<String, OwnedValue>) -> Vec<Field> {
    let number = |value: &Value<'_>| match *value {
        Value::I64(n) => Some(n),
        Value::I32(n) => Some(n.into()),
        Value::U32(n) => Some(n.into()),
        Value::U64(n) => i64::try_from(n).ok(),
        _ => None,
    };
    values
        .iter()
        .filter_map(|(name, value)| {
            let value: &Value<'_> = value;
            let yes = || bool::try_from(value).ok();
            match name.as_str() {
                "count" => number(value).map(Field::Count),
                "count-visible" => yes().map(Field::CountVisible),
                "progress" => f64::try_from(value).ok().map(Field::Progress),
                "progress-visible" => yes().map(Field::ProgressVisible),
                "urgent" => yes().map(Field::Urgent),
                _ => None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(value: impl Into<Value<'static>>) -> OwnedValue {
        value.into().try_to_owned().unwrap()
    }

    #[test]
    fn values_of_the_wrong_type_are_left_out() {
        let values = HashMap::from([
            ("count".to_owned(), owned("three")),
            ("count-visible".to_owned(), owned(1_i32)),
            ("progress".to_owned(), owned(true)),
            ("urgent".to_owned(), owned("yes")),
            ("quicklist".to_owned(), owned("/menu")),
            ("progress-visible".to_owned(), owned(true)),
        ]);
        assert_eq!(fields(&values), [Field::ProgressVisible(true)]);
        let values = HashMap::from([("count".to_owned(), owned(5_u32))]);
        assert_eq!(fields(&values), [Field::Count(5)]);
    }

    #[test]
    fn only_media_players_are_asked() {
        assert!(is_player("org.mpris.MediaPlayer2.tune"));
        assert!(!is_player("org.mpris.MediaPlayer2"));
        assert!(!is_player("org.example.App"));
    }
}
