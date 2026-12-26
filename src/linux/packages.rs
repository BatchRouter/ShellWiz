//! Installing and removing software through PackageKit, for every page that
//! needs it.
use crate::control;
use std::{
    collections::HashMap,
    process::{Command, Stdio},
};
use zbus::{
    Message,
    blocking::{Connection, MessageIterator, fdo::DBusProxy},
    message::Type,
    zvariant::{OwnedObjectPath, OwnedValue},
};

pub const SERVICE: &str = "org.freedesktop.PackageKit";
pub const PATH: &str = "/org/freedesktop/PackageKit";
pub const INSTALLED: u64 = 1 << 2;
const TRANSACTION: &str = "org.freedesktop.PackageKit.Transaction";
const BUS: &str = "org.freedesktop.DBus";

/// PackageKit's flags are bit sets of its enum values.
pub const ONLY_TRUSTED: u64 = 1 << 1;
pub const SIMULATE: u64 = 1 << 2;
pub const NO_FILTER: u64 = 1 << 1;
/// Not installed, the newest, and for this kind of processor.
const FRESH: u64 = 1 << 3 | 1 << 16 | 1 << 18;
pub const WAITING_FOR_LOCK: u32 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Install,
    Remove,
    Update,
    Downgrade,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub kind: ChangeKind,
    pub name: String,
    pub version: String,
    pub arch: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Another program holds the package lock.
    Busy,
    Other(String),
}

impl From<String> for Failure {
    fn from(text: String) -> Self {
        Self::Other(text)
    }
}

/// One line of a simulated run. `None` for steps that change nothing.
pub fn change(info: u32, id: &str) -> Option<Change> {
    let kind = match info {
        11 => ChangeKind::Update,
        12 => ChangeKind::Install,
        13 | 15 | 27 => ChangeKind::Remove,
        20 => ChangeKind::Downgrade,
        // Downloading, cleaning up, finished, preparing, decompressing.
        10 | 14 | 18 | 21 | 22 => return None,
        _ => ChangeKind::Other,
    };
    let (name, version, arch) = parts(id);
    Some(Change {
        kind,
        name,
        version,
        arch,
    })
}

/// A package id is `name;version;arch;source`.
pub fn parts(id: &str) -> (String, String, String) {
    let mut parts = id.split(';').map(str::to_owned);
    let mut next = || parts.next().unwrap_or_default();
    (next(), next(), next())
}

pub enum Event {
    Package(u32, String, String),
    /// The package being worked on.
    Item(String),
    Status(u32),
    Percentage(u32),
    Restart(u32),
}

fn absent(_: zbus::Error) -> Failure {
    Failure::Other("This system has no update service this page can use.".into())
}

/// Runs one PackageKit transaction and reports its signals until it ends.
pub fn transaction<B>(method: &str, body: &B, on: impl FnMut(Event)) -> Result<(), Failure>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let bus = control::asking_bus().map_err(absent)?;
    transaction_on(&bus, method, body, on)
}

fn transaction_on<B>(
    bus: &Connection,
    method: &str,
    body: &B,
    mut on: impl FnMut(Event),
) -> Result<(), Failure>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let lost = || Failure::Other("The update service stopped answering.".into());
    let reply = bus
        .call_method(Some(SERVICE), PATH, Some(SERVICE), "CreateTransaction", &())
        .map_err(absent)?;
    let path: OwnedObjectPath = reply.body().deserialize().map_err(absent)?;
    // The bus itself says who answered, and only that one reports on the work.
    let header = reply.header();
    let service = header.sender().map(|name| name.as_str()).ok_or_else(lost)?;
    let messages = listen(bus, path.as_str(), service).map_err(|_| lost())?;
    // Lets the system ask for a password, and keeps summaries readable.
    let locale = std::env::var("LANG").unwrap_or_else(|_| "en_US.UTF-8".into());
    let hints = [
        "interactive=true".to_owned(),
        "background=false".to_owned(),
        format!("locale={locale}"),
    ];
    let call = Message::method_call(path.as_str(), method)
        .and_then(|call| call.destination(SERVICE))
        .and_then(|call| call.interface(TRANSACTION))
        .and_then(|call| call.build(body))
        .map_err(|_| lost())?;
    let serial = call.primary_header().serial_num();
    bus.call_method(
        Some(SERVICE),
        path.as_str(),
        Some(TRANSACTION),
        "SetHints",
        &(&hints[..],),
    )
    .map_err(|_| lost())?;
    // The reply arrives among the signals, so nothing waits with a full queue.
    bus.send(&call).map_err(|_| lost())?;

    let mut error = None;
    for message in messages {
        let message = message.map_err(|_| lost())?;
        let header = message.header();
        if header.message_type() == Type::Error && header.reply_serial() == Some(serial) {
            return Err(refused(&zbus::Error::from(message.clone())));
        }
        if header.message_type() != Type::Signal {
            continue;
        }
        let member = header.member().map_or("", |m| m.as_str());
        let sender = header.sender().map_or("", |name| name.as_str());
        let body = message.body();
        // Any program may send signals that look like these.
        if sender != service && sender != BUS {
            continue;
        }
        if member == "NameOwnerChanged" && sender == BUS {
            if let Ok((name, old, _)) = body.deserialize::<(String, String, String)>()
                && name == SERVICE
                && !old.is_empty()
            {
                return Err(lost());
            }
            continue;
        }
        if header.path().is_none_or(|p| p.as_str() != path.as_str()) {
            continue;
        }
        match member {
            "Package" => {
                if let Ok((info, id, summary)) = body.deserialize::<(u32, String, String)>() {
                    on(Event::Package(info & 0xffff, id, summary));
                }
            }
            "ItemProgress" => {
                if let Ok((id, _, _)) = body.deserialize::<(String, u32, u32)>() {
                    on(Event::Item(id));
                }
            }
            "PropertiesChanged" => {
                type Changed = (String, HashMap<String, OwnedValue>, Vec<String>);
                if let Ok((_, values, _)) = body.deserialize::<Changed>() {
                    let number = |name: &str| values.get(name)?.downcast_ref::<u32>().ok();
                    if let Some(status) = number("Status") {
                        on(Event::Status(status));
                    }
                    if let Some(percent) = number("Percentage") {
                        on(Event::Percentage(percent));
                    }
                }
            }
            "RequireRestart" => {
                if let Ok((kind, _)) = body.deserialize::<(u32, String)>() {
                    on(Event::Restart(kind));
                }
            }
            "ErrorCode" => {
                if let Ok((code, details)) = body.deserialize::<(u32, String)>() {
                    error = Some(reason(code, &details));
                }
            }
            "EulaRequired" | "MediaChangeRequired" | "RepoSignatureRequired" => {
                error = Some(Failure::Other(
                    "An update needs an answer this page cannot give. Use the update manager."
                        .into(),
                ));
            }
            "Finished" => {
                let (exit, _): (u32, u32) = body.deserialize().map_err(|_| lost())?;
                return match exit {
                    1 => Ok(()),
                    // Needs untrusted packages, which are never installed.
                    8 => Err(Failure::Other(
                        "An update is not signed by its source, so it was not installed.".into(),
                    )),
                    _ => {
                        Err(error
                            .unwrap_or_else(|| Failure::Other("The work did not finish.".into())))
                    }
                };
            }
            "Destroy" => return Err(error.unwrap_or_else(lost)),
            _ => {}
        }
    }
    Err(lost())
}

/// Subscribes before the work is asked for, so no signal is missed.
fn listen(bus: &Connection, path: &str, service: &str) -> zbus::Result<MessageIterator> {
    let daemon = DBusProxy::new(bus)?;
    let rules = [
        format!("type='signal',sender='{service}',path='{path}'"),
        format!("type='signal',sender='{BUS}',member='NameOwnerChanged',arg0='{SERVICE}'"),
    ];
    for rule in &rules {
        daemon.add_match_rule(rule.as_str().try_into()?)?;
    }
    Ok(MessageIterator::from(bus))
}

pub fn reason(code: u32, details: &str) -> Failure {
    let text = match code {
        // Could not get the lock, or needs it.
        26 | 67 => return Failure::Busy,
        2 => "There is no network connection.",
        5 | 30 | 31 => "A software source could not be verified, so nothing was installed from it.",
        46 => "There is not enough free space.",
        48 => "Nothing changed, because the system did not get permission.",
        _ => details
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("The update service gave no reason."),
    };
    Failure::Other(text.to_owned())
}

fn refused(error: &zbus::Error) -> Failure {
    Failure::Other(match error {
        zbus::Error::MethodError(name, _, _) if name.contains("RefusedByPolicy") => {
            "Nothing changed, because the system did not get permission.".to_owned()
        }
        error => control::refused(error),
    })
}

/// Installs what the sources of this system have of these packages. `right`
/// sorts out one that only shares its name.
pub fn install_named(
    names: &[String],
    right: impl Fn(&str, &[String]) -> bool,
) -> Result<(), Failure> {
    let mut found: Vec<(String, String)> = Vec::new();
    transaction("Resolve", &(FRESH, names), |event| {
        if let Event::Package(_, id, _) = event {
            let name = parts(&id).0;
            if names.contains(&name) && !found.iter().any(|(known, _)| *known == name) {
                found.push((name, id));
            }
        }
    })?;
    let there: Vec<String> = found.iter().map(|(name, _)| name.clone()).collect();
    found.retain(|(name, _)| right(name, &there));
    if found.is_empty() {
        let none = "The software sources of this system do not have it.";
        return Err(Failure::Other(none.into()));
    }
    let ids: Vec<&str> = found.iter().map(|(_, id)| id.as_str()).collect();
    transaction("InstallPackages", &(ONLY_TRUSTED, ids), |_| {})
}

/// Runs a tool that installs. Its output goes nowhere that can close, so the
/// install survives this program.
pub fn install_with(program: &str, arguments: &[&str]) -> Result<(), Failure> {
    // The person's own folder where there is one, and never a file already there.
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, Into::into);
    let errors = folder.join(format!("install-{}.log", std::process::id()));
    let _ = std::fs::remove_file(&errors);
    let log = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&errors)
        .map_err(|error| Failure::Other(format!("Could not start. {error}")))?;
    let status = Command::new(program)
        .args(arguments)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .status();
    let text = std::fs::read_to_string(&errors).unwrap_or_default();
    let _ = std::fs::remove_file(&errors);
    let status = status.map_err(|error| Failure::Other(format!("Could not start. {error}")))?;
    if status.success() {
        return Ok(());
    }
    if program == "pkexec" && matches!(status.code(), Some(126 | 127)) {
        return Err(Failure::Other(
            "Nothing changed, because the system did not get permission.".into(),
        ));
    }
    Err(tool_failure(&text))
}

pub fn tool_failure(errors: &str) -> Failure {
    if errors.contains("Could not get lock") || errors.contains("Unable to acquire the dpkg") {
        return Failure::Busy;
    }
    let line = errors
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("It gave no reason.");
    Failure::Other(line.trim_start_matches("E: ").to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        process::Child,
        sync::mpsc::{Receiver, Sender, channel},
    };
    use zbus::blocking::connection::Builder;

    const WORK: &str = "/1_abc";

    struct Daemon(Child);
    impl Drop for Daemon {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    struct Service;
    #[zbus::interface(name = "org.freedesktop.PackageKit")]
    impl Service {
        fn create_transaction(&self) -> OwnedObjectPath {
            OwnedObjectPath::try_from(WORK).unwrap()
        }
    }

    struct Work(Sender<()>);
    #[zbus::interface(name = "org.freedesktop.PackageKit.Transaction")]
    impl Work {
        fn set_hints(&self, _hints: Vec<String>) {}
        fn update_packages(&self) {
            let _ = self.0.send(());
        }
    }

    #[test]
    fn only_the_service_itself_reports_on_the_work() {
        let Ok(mut child) = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
        else {
            return; // Nothing to make a private bus with.
        };
        let output = child.stdout.take().unwrap();
        let _daemon = Daemon(child);
        let mut address = String::new();
        BufReader::new(output).read_line(&mut address).unwrap();
        let connect = || Builder::address(address.trim()).unwrap();

        let (sender, asked): (_, Receiver<()>) = channel();
        let service = connect()
            .name(SERVICE)
            .and_then(|bus| bus.serve_at(PATH, Service))
            .and_then(|bus| bus.serve_at(WORK, Work(sender)))
            .and_then(Builder::build)
            .unwrap();
        let (person, other) = (connect().build().unwrap(), connect().build().unwrap());
        // Straight to the page, so no match rule can keep it away.
        let page = person.unique_name().unwrap().to_string();
        std::thread::spawn(move || {
            asked.recv().unwrap();
            let package = |bus: &Connection, to: Option<&str>, name: &str| {
                let body = (12_u32, format!("{name};1;all;x"), "");
                bus.emit_signal(to, WORK, TRANSACTION, "Package", &body)
                    .unwrap();
            };
            let gone = (SERVICE, ":1.0", "");
            package(&other, Some(&page), "forged");
            other
                .emit_signal(Some(&*page), "/x", BUS, "NameOwnerChanged", &gone)
                .unwrap();
            other
                .emit_signal(Some(&*page), WORK, TRANSACTION, "Finished", &(1_u32, 5_u32))
                .unwrap();
            // The answer proves that the bus has passed all of that on.
            other
                .call_method(Some(BUS), "/", Some(BUS), "GetId", &())
                .unwrap();
            package(&service, None, "real");
            service
                .emit_signal(None::<&str>, WORK, TRANSACTION, "Finished", &(2_u32, 5_u32))
                .unwrap();
        });
        let mut seen = Vec::new();
        let result = transaction_on(&person, "UpdatePackages", &(), |event| {
            if let Event::Package(_, id, _) = event {
                seen.push(id);
            }
        });
        assert_eq!(seen, ["real;1;all;x"]);
        let failed = Failure::Other("The work did not finish.".into());
        assert_eq!(result, Err(failed));
    }
}
