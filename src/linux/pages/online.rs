//! The service for online accounts that GNOME, Cinnamon and others share.
use super::super::hardware::bus;
use super::{Account, Use};
use crate::control::{self, Properties};
use std::{collections::HashMap, path::PathBuf, process::Command, sync::OnceLock};
use zbus::zvariant::{OwnedObjectPath, Value};

const SERVICE: &str = "org.gnome.OnlineAccounts";
const ROOT: &str = "/org/gnome/OnlineAccounts";
const ACCOUNT: &str = "org.gnome.OnlineAccounts.Account";

static CHANGES: bus::Changes = bus::Changes::new();

type Objects = HashMap<OwnedObjectPath, HashMap<String, Properties>>;

pub fn watch() {
    CHANGES.watch_on(SERVICE, control::session_bus);
}

pub fn changes() -> u64 {
    CHANGES.count()
}

pub fn present() -> bool {
    control::session_bus().is_ok_and(|bus| bus::knows(&bus, SERVICE))
}

/// The service names a use only while it is on. One that is off says so in the
/// account itself, and one that the provider does not have says neither.
fn uses(parts: &HashMap<String, Properties>, account: &Properties) -> Vec<(Use, bool)> {
    let known = |what: &Use| {
        let off = bus::value(account, &format!("{}Disabled", what.name())).unwrap_or(false);
        let on = parts.contains_key(&format!("{SERVICE}.{}", what.name()));
        (on || off).then_some((*what, !off))
    };
    Use::ALL.iter().filter_map(known).collect()
}

fn accounts(objects: Objects) -> Vec<Account> {
    let mut accounts: Vec<_> = objects
        .into_iter()
        .filter_map(|(path, parts)| {
            let values = parts.get(ACCOUNT)?;
            let mut name = bus::text(values, "PresentationIdentity");
            if name.is_empty() {
                name = bus::text(values, "Identity");
            }
            Some(Account {
                path: path.to_string(),
                provider: bus::text(values, "ProviderName"),
                name,
                signed_out: bus::value(values, "AttentionNeeded").unwrap_or(false),
                locked: bus::value(values, "IsLocked").unwrap_or(false),
                uses: uses(&parts, values),
            })
        })
        .collect();
    accounts.sort_by_key(|account| (account.provider.to_lowercase(), account.name.to_lowercase()));
    accounts
}

pub fn read() -> Result<Vec<Account>, String> {
    let ask = || -> zbus::Result<Objects> {
        control::session_bus()?
            .call_method(
                Some(SERVICE),
                ROOT,
                Some("org.freedesktop.DBus.ObjectManager"),
                "GetManagedObjects",
                &(),
            )?
            .body()
            .deserialize()
    };
    ask()
        .map(accounts)
        .map_err(|_| "The online accounts cannot be read on this computer.".to_owned())
}

pub fn set_use(path: &str, what: Use, on: bool) -> Result<(), String> {
    let name = format!("{}Disabled", what.name());
    let set = || {
        control::session_bus()?.call_method(
            Some(SERVICE),
            path,
            Some("org.freedesktop.DBus.Properties"),
            "Set",
            &(ACCOUNT, name.as_str(), Value::from(!on)),
        )
    };
    set()
        .map(drop)
        .map_err(|_| "The system did not change this account.".to_owned())
}

pub fn remove(path: &str) -> Result<(), String> {
    let remove =
        || control::session_bus()?.call_method(Some(SERVICE), path, Some(ACCOUNT), "Remove", &());
    remove()
        .map(drop)
        .map_err(|_| "The system did not remove this account.".to_owned())
}

/// The window that signs in, with what it needs to be told.
pub fn window() -> Option<&'static (PathBuf, &'static [&'static str])> {
    static FOUND: OnceLock<Option<(PathBuf, &[&str])>> = OnceLock::new();
    let find = || {
        let known: [(&str, &[&str]); 2] = [
            ("gnome-online-accounts-gtk", &[]),
            ("gnome-control-center", &["online-accounts"]),
        ];
        known
            .into_iter()
            .find_map(|(name, words)| Some((crate::old_links::program(name)?, words)))
    };
    FOUND.get_or_init(find).as_ref()
}

pub fn sign_in() -> Result<(), String> {
    let (program, words) = window().ok_or("This system has no window for signing in.")?;
    let mut command = Command::new(program);
    command.args(*words);
    shellwiz::catalog::detach(command)
        .map_err(|error| format!("The window for signing in did not open: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::OwnedValue;

    fn values(list: &[(&str, Value<'static>)]) -> Properties {
        let own = |(name, value): &(&str, Value<'static>)| {
            let value = OwnedValue::try_from(value.try_clone().unwrap()).unwrap();
            ((*name).to_owned(), value)
        };
        list.iter().map(own).collect()
    }

    fn object(account: &[(&str, Value<'static>)], on: &[&str]) -> HashMap<String, Properties> {
        let mut parts = HashMap::from([(ACCOUNT.to_owned(), values(account))]);
        for name in on {
            parts.insert(format!("{SERVICE}.{name}"), Properties::new());
        }
        parts
    }

    #[test]
    fn accounts_say_what_they_are_used_for() {
        let path = |id: &str| OwnedObjectPath::try_from(format!("{ROOT}/Accounts/{id}")).unwrap();
        let one = [
            ("ProviderName", Value::from("Nextcloud")),
            ("PresentationIdentity", Value::from("kim@example.org")),
            ("CalendarDisabled", Value::from(true)),
            ("MailDisabled", Value::from(false)),
        ];
        let two = [
            ("ProviderName", Value::from("IMAP and SMTP")),
            ("Identity", Value::from("kim@example.net")),
            ("AttentionNeeded", Value::from(true)),
            ("IsLocked", Value::from(true)),
        ];
        let found = accounts(HashMap::from([
            (path("one"), object(&one, &["Files", "Contacts"])),
            (path("two"), object(&two, &["Mail"])),
            // The manager is an object of the same service.
            (path("three"), HashMap::new()),
        ]));
        assert_eq!(found.len(), 2);
        let (mail, cloud) = (&found[0], &found[1]);
        assert_eq!(mail.name, "kim@example.net");
        assert!(mail.signed_out && mail.locked);
        assert_eq!(mail.uses, [(Use::Mail, true)]);
        assert_eq!(cloud.provider, "Nextcloud");
        let uses = [
            (Use::Calendar, false),
            (Use::Contacts, true),
            (Use::Files, true),
        ];
        assert_eq!(cloud.uses, uses);
    }
}
