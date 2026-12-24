//! Tray icons of running apps: StatusNotifierItem over the session bus.
//! ShellWiz is the watcher when the desktop has none, and a host of it otherwise.
use super::menu::{self, Menu};
use eframe::egui;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::Duration,
};
use zbus::{
    MatchRule,
    blocking::{Connection, MessageIterator, connection::Builder, fdo::DBusProxy},
    fdo::RequestNameFlags,
    message::{Header, Message, Type},
    zvariant::{ObjectPath, OwnedValue, Value},
};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const DEFAULT_PATH: &str = "/StatusNotifierItem";
const DBUS_MENU: &str = "com.canonical.dbusmenu";
const BUS: &str = "org.freedesktop.DBus";
const TIMEOUT: Duration = Duration::from_secs(2);
const MAX_ITEMS: usize = 64;
const MAX_TEXT: usize = 200;
const ITEM_GONE: &str = "The selected tray app is no longer available.";

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Key {
    service: String,
    path: String,
}

#[derive(Clone, Default)]
pub(super) struct Picture {
    pub name: String,
    pub theme: Option<PathBuf>,
    pub pixmaps: Vec<(i32, i32, Vec<u8>)>,
}

#[derive(Clone)]
pub(super) struct Item {
    pub name: String,
    pub key: Key,
    pub enabled: bool,
    pub id: String,
    pub picture: Picture,
}

#[derive(Clone)]
struct Live {
    item: Item,
    /// The unique bus name that sends the item's signals.
    owner: String,
    passive: bool,
    menu: Option<String>,
    item_is_menu: bool,
}

enum Event {
    Register(Key),
    Signal(Message),
}

#[derive(Default)]
struct Shared {
    items: Mutex<Vec<Live>>,
    generation: AtomicU64,
    wake: OnceLock<egui::Context>,
}

impl Shared {
    fn items(&self) -> std::sync::MutexGuard<'_, Vec<Live>> {
        self.items.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn changed(&self) {
        self.generation.fetch_add(1, Ordering::Release);
        if let Some(ctx) = self.wake.get() {
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
    }
}

fn shared() -> &'static Shared {
    static SHARED: OnceLock<Shared> = OnceLock::new();
    SHARED.get_or_init(Shared::default)
}

/// Connects once. Apps look for a tray when they start, so this runs early.
fn service() -> Result<&'static Connection, String> {
    static SERVICE: OnceLock<Result<Connection, String>> = OnceLock::new();
    SERVICE
        .get_or_init(|| {
            connect().map_err(|_| "No tray: the session message bus is not available.".into())
        })
        .as_ref()
        .map_err(Clone::clone)
}

pub(super) fn start(ctx: &egui::Context) {
    let _ = shared().wake.set(ctx.clone());
    let _ = std::thread::Builder::new()
        .name("tray-start".into())
        .spawn(|| {
            let _ = service();
        });
}

/// Changes whenever an item appears, leaves or looks different.
pub(super) fn generation() -> u64 {
    shared().generation.load(Ordering::Acquire)
}

pub(super) fn read() -> Result<Vec<Item>, String> {
    service()?;
    Ok(shared()
        .items()
        .iter()
        .filter(|live| !live.passive)
        .map(|live| live.item.clone())
        .collect())
}

struct Watcher(Mutex<Sender<Event>>);

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    fn register_status_notifier_item(&self, service: &str, #[zbus(header)] header: Header<'_>) {
        let sender = header.sender().map(|s| s.as_str()).unwrap_or_default();
        if let Some(key) = registration(service, sender)
            && let Ok(events) = self.0.lock()
        {
            let _ = events.send(Event::Register(key));
        }
    }

    fn register_status_notifier_host(&self, _service: &str) {}

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        shared()
            .items()
            .iter()
            .map(|live| live.item.key.registered())
            .collect()
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }
}

impl Key {
    fn registered(&self) -> String {
        format!("{}{}", self.service, self.path)
    }
}

/// Apps register with a bus name, an object path, or a watcher's "name/path".
fn registration(argument: &str, sender: &str) -> Option<Key> {
    let (service, path) = if argument.starts_with('/') {
        (sender, argument)
    } else {
        match argument.find('/') {
            Some(at) => argument.split_at(at),
            None => (argument, DEFAULT_PATH),
        }
    };
    let valid =
        zbus::names::BusName::try_from(service).is_ok() && ObjectPath::try_from(path).is_ok();
    valid.then(|| Key {
        service: service.into(),
        path: path.into(),
    })
}

fn connect() -> zbus::Result<Connection> {
    let (events, inbox) = mpsc::channel();
    let connection = Builder::session()?
        .method_timeout(TIMEOUT)
        .serve_at(WATCHER_PATH, Watcher(Mutex::new(events.clone())))?
        .build()?;
    let messages = MessageIterator::from(&connection);
    let bus = DBusProxy::new(&connection)?;
    for interface in [ITEM, WATCHER, "org.freedesktop.DBus.Properties"] {
        let mut rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(interface)?;
        if interface == "org.freedesktop.DBus.Properties" {
            rule = rule.arg(0, ITEM)?;
        }
        bus.add_match_rule(rule.build())?;
    }
    bus.add_match_rule(
        MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(BUS)?
            .member("NameOwnerChanged")?
            .build(),
    )?;
    // Signals are drained on their own thread. Calls made while handling one
    // must never wait behind a full queue.
    std::thread::Builder::new()
        .name("tray-signals".into())
        .spawn(move || {
            for message in messages.flatten() {
                if message.message_type() == Type::Signal
                    && events.send(Event::Signal(message)).is_err()
                {
                    break;
                }
            }
        })?;
    // Without the queue flag the bus hands the name over when its owner leaves.
    // A desktop that starts later may take it back.
    connection.request_name_with_flags(WATCHER, RequestNameFlags::AllowReplacement.into())?;
    let host = format!("org.kde.StatusNotifierHost-{}", std::process::id());
    connection.request_name(host.as_str())?;
    let mut tray = Tray {
        connection: connection.clone(),
        host,
    };
    tray.watcher_changed();
    std::thread::Builder::new()
        .name("tray-host".into())
        .spawn(move || tray.run(inbox))?;
    Ok(connection)
}

struct Tray {
    connection: Connection,
    host: String,
}

impl Tray {
    fn run(&mut self, inbox: Receiver<Event>) {
        while let Ok(first) = inbox.recv() {
            // Apps often send several signals for one change.
            std::thread::sleep(Duration::from_millis(40));
            let mut reload = Vec::new();
            for event in std::iter::once(first).chain(inbox.try_iter()) {
                match event {
                    Event::Register(key) => self.add(key),
                    Event::Signal(message) => self.signal(&message, &mut reload),
                }
            }
            reload.sort_by(|a: &Key, b| (&a.service, &a.path).cmp(&(&b.service, &b.path)));
            reload.dedup();
            for key in reload {
                self.add(key);
            }
        }
    }

    fn signal(&mut self, message: &Message, reload: &mut Vec<Key>) {
        let header = message.header();
        let (Some(interface), Some(member)) = (header.interface(), header.member()) else {
            return;
        };
        let sender = header.sender().map(|s| s.as_str()).unwrap_or_default();
        let path = header.path().map(|p| p.as_str()).unwrap_or_default();
        match (interface.as_str(), member.as_str()) {
            (BUS, "NameOwnerChanged") if sender == BUS => {
                let Ok((name, _, new)) = message.body().deserialize::<(String, String, String)>()
                else {
                    return;
                };
                if name == WATCHER {
                    if !new.is_empty() {
                        self.watcher_changed();
                    }
                } else if new.is_empty() {
                    self.remove(|live| live.owner == name || live.item.key.service == name);
                }
            }
            (WATCHER, "StatusNotifierItemRegistered" | "StatusNotifierItemUnregistered") => {
                if self.is_watcher() {
                    return;
                }
                let Ok(argument) = message.body().deserialize::<String>() else {
                    return;
                };
                if let Some(key) = registration(&argument, sender) {
                    if member.as_str() == "StatusNotifierItemRegistered" {
                        self.add(key);
                    } else {
                        self.remove(|live| live.item.key == key);
                    }
                }
            }
            _ => reload.extend(
                shared()
                    .items()
                    .iter()
                    .filter(|live| live.owner == sender && live.item.key.path == path)
                    .map(|live| live.item.key.clone()),
            ),
        }
    }

    fn owner(&self, name: &str) -> Option<String> {
        DBusProxy::new(&self.connection)
            .ok()?
            .get_name_owner(name.try_into().ok()?)
            .ok()
            .map(|owner| owner.to_string())
    }

    fn is_watcher(&self) -> bool {
        let own = self.connection.unique_name().map(|name| name.as_str());
        self.owner(WATCHER).as_deref() == own
    }

    fn emit<B>(&self, member: &str, body: &B)
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        let _ = self
            .connection
            .emit_signal(None::<&str>, WATCHER_PATH, WATCHER, member, body);
    }

    /// Either this process is the watcher now, or it joins the one that is.
    fn watcher_changed(&mut self) {
        if self.is_watcher() {
            self.emit("StatusNotifierHostRegistered", &());
            return;
        }
        let _ = self.connection.call_method(
            Some(WATCHER),
            WATCHER_PATH,
            Some(WATCHER),
            "RegisterStatusNotifierHost",
            &(self.host.as_str()),
        );
        let registered = self
            .property(
                WATCHER,
                WATCHER_PATH,
                WATCHER,
                "RegisteredStatusNotifierItems",
            )
            .and_then(|value| Vec::<String>::try_from(value).ok())
            .unwrap_or_default();
        for argument in registered.iter().take(MAX_ITEMS) {
            if let Some(key) = registration(argument, "") {
                self.add(key);
            }
        }
    }

    fn property(
        &self,
        service: &str,
        path: &str,
        interface: &str,
        name: &str,
    ) -> Option<OwnedValue> {
        self.connection
            .call_method(
                Some(service),
                path,
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(interface, name),
            )
            .ok()?
            .body()
            .deserialize()
            .ok()
    }

    /// Reads an item and adds it, or updates the one already listed.
    fn add(&mut self, key: Key) {
        let known = shared().items().iter().any(|live| live.item.key == key);
        if !known && shared().items().len() >= MAX_ITEMS {
            return;
        }
        let Some(owner) = self.owner(&key.service) else {
            self.remove(|live| live.item.key == key);
            return;
        };
        let Ok(properties) = self
            .connection
            .call_method(
                Some(key.service.as_str()),
                key.path.as_str(),
                Some("org.freedesktop.DBus.Properties"),
                "GetAll",
                &(ITEM),
            )
            .and_then(|reply| reply.body().deserialize::<HashMap<String, OwnedValue>>())
        else {
            // A busy app keeps what was already shown.
            return;
        };
        let registered = key.registered();
        let live = live(key, owner, properties);
        let mut items = shared().items();
        if let Some(old) = items.iter_mut().find(|old| old.item.key == live.item.key) {
            *old = live;
            drop(items);
        } else {
            items.push(live);
            drop(items);
            if self.is_watcher() {
                self.emit("StatusNotifierItemRegistered", &registered);
            }
        }
        shared().changed();
    }

    fn remove(&mut self, gone: impl Fn(&Live) -> bool) {
        let mut removed = Vec::new();
        shared().items().retain(|live| {
            let gone = gone(live);
            if gone {
                removed.push(live.item.key.registered());
            }
            !gone
        });
        if removed.is_empty() {
            return;
        }
        if self.is_watcher() {
            for item in removed {
                self.emit("StatusNotifierItemUnregistered", &item);
            }
        }
        shared().changed();
    }
}

fn short(text: &str) -> String {
    text.trim().chars().take(MAX_TEXT).collect()
}

fn live(key: Key, owner: String, mut properties: HashMap<String, OwnedValue>) -> Live {
    let text = |name: &str| {
        properties
            .get(name)
            .and_then(|value| value.downcast_ref::<&str>().ok())
            .map(short)
            .unwrap_or_default()
    };
    let (id, title, status) = (text("Id"), text("Title"), text("Status"));
    let theme = properties
        .get("IconThemePath")
        .and_then(|value| value.downcast_ref::<&str>().ok())
        .filter(|path| !path.is_empty())
        .map(PathBuf::from);
    let (icon_name, attention_name) = (text("IconName"), text("AttentionIconName"));
    let menu = properties
        .get("Menu")
        .and_then(|value| value.downcast_ref::<ObjectPath<'_>>().ok())
        .map(|path| path.to_string())
        .filter(|path| path != "/" && path != "/NO_DBUSMENU");
    let item_is_menu = properties
        .get("ItemIsMenu")
        .and_then(|value| value.downcast_ref::<bool>().ok())
        .unwrap_or(false);
    let tip = properties
        .remove("ToolTip")
        .and_then(tool_tip)
        .unwrap_or_default();
    let mut pixmaps = |name: &str| {
        let mut sizes = properties
            .remove(name)
            .and_then(|value| Vec::<(i32, i32, Vec<u8>)>::try_from(value).ok())
            .unwrap_or_default();
        // Oversized art is never drawn, so it is not kept either.
        sizes.retain(|&(width, height, _)| width <= 512 && height <= 512);
        sizes
    };
    let attention = status == "NeedsAttention";
    let mut picture = Picture {
        name: icon_name,
        theme,
        pixmaps: pixmaps("IconPixmap"),
    };
    if attention {
        let urgent = pixmaps("AttentionIconPixmap");
        if !attention_name.is_empty() || !urgent.is_empty() {
            picture.name = attention_name;
            picture.pixmaps = urgent;
        }
    }
    Live {
        item: Item {
            name: label(&title, &tip, &id),
            key,
            enabled: true,
            id,
            picture,
        },
        owner,
        passive: status == "Passive",
        menu,
        item_is_menu,
    }
}

/// The tooltip's title and text. Its icon is not shown.
fn tool_tip(value: OwnedValue) -> Option<String> {
    type Tip = (String, Vec<(i32, i32, Vec<u8>)>, String, String);
    let (_, _, title, body) = Tip::try_from(value).ok()?;
    let body = crate::notices::plain(&body);
    Some(short(&format!("{title}\n{body}")))
}

/// The first line names the tile, and hovering shows the rest.
fn label(title: &str, tip: &str, id: &str) -> String {
    let first = [title, tip.lines().next().unwrap_or_default(), id]
        .into_iter()
        .map(str::trim)
        .find(|name| !name.is_empty())
        .unwrap_or("Tray app");
    let rest = tip
        .lines()
        .filter(|line| !line.trim().is_empty() && line.trim() != first)
        .collect::<Vec<_>>()
        .join("\n");
    if rest.is_empty() {
        first.into()
    } else {
        format!("{first}\n{rest}")
    }
}

fn find(key: &Key) -> Result<Live, String> {
    shared()
        .items()
        .iter()
        .find(|live| &live.item.key == key)
        .cloned()
        .ok_or_else(|| ITEM_GONE.into())
}

/// The mouse position on the screen, where apps open their own windows.
fn pointer() -> (i32, i32) {
    use x11rb::protocol::xproto::ConnectionExt as _;
    crate::wm::x11::server()
        .and_then(|server| {
            server
                .connection
                .query_pointer(server.root)
                .ok()?
                .reply()
                .ok()
        })
        .map_or((0, 0), |p| (p.root_x.into(), p.root_y.into()))
}

fn ask(connection: &Connection, key: &Key, method: &str) -> zbus::Result<()> {
    connection
        .call_method(
            Some(key.service.as_str()),
            key.path.as_str(),
            Some(ITEM),
            method,
            &pointer(),
        )
        .map(drop)
}

/// A click, or a right click. Returns a menu when ShellWiz has to draw it.
pub(super) fn act(key: &Key, context: bool) -> Result<Option<Menu>, String> {
    let connection = service()?;
    let live = find(key)?;
    let has_menu = live.menu.is_some();
    if context {
        if has_menu {
            return menu(key, 0).map(Some);
        }
        return ask(connection, key, "ContextMenu")
            .map(|()| None)
            .map_err(|_| "This tray app has no menu.".into());
    }
    if !(live.item_is_menu && has_menu) && ask(connection, key, "Activate").is_ok() {
        return Ok(None);
    }
    if has_menu {
        return menu(key, 0).map(Some);
    }
    ask(connection, key, "ContextMenu")
        .map(|()| None)
        .map_err(|_| "This tray app did not respond to the click.".into())
}

/// The entries below one menu item. Zero is the whole menu.
pub(super) fn menu(key: &Key, parent: i32) -> Result<Menu, String> {
    const FAILED: &str = "Could not read this app's menu.";
    let connection = service()?;
    let live = find(key)?;
    let path = live.menu.ok_or(FAILED)?;
    let target = (Some(key.service.as_str()), path.as_str(), Some(DBUS_MENU));
    // Some apps fill a menu only when told that it is about to open.
    let _ = connection.call_method(target.0, target.1, target.2, "AboutToShow", &(parent));
    let _ = connection.call_method(
        target.0,
        target.1,
        target.2,
        "Event",
        &(parent, "opened", Value::from(0i32), 0u32),
    );
    let reply = connection
        .call_method(
            target.0,
            target.1,
            target.2,
            "GetLayout",
            &(parent, -1i32, Vec::<&str>::new()),
        )
        .map_err(|_| FAILED)?;
    let (_, layout) = reply
        .body()
        .deserialize::<(u32, menu::Layout)>()
        .map_err(|_| FAILED)?;
    let title = live.item.name.lines().next().unwrap_or_default().to_owned();
    Ok(Menu {
        key: key.clone(),
        title,
        entries: menu::parse(layout),
    })
}

/// Tells the app that a menu entry was chosen.
pub(super) fn click(key: &Key, id: i32) -> Result<(), String> {
    let connection = service()?;
    let path = find(key)?.menu.ok_or(ITEM_GONE)?;
    let time = x11rb::CURRENT_TIME;
    connection
        .call_method(
            Some(key.service.as_str()),
            path.as_str(),
            Some(DBUS_MENU),
            "Event",
            &(id, "clicked", Value::from(0i32), time),
        )
        .map(drop)
        .map_err(|_| "The app did not accept the menu choice.".into())
}

#[cfg(test)]
pub(super) fn test_key() -> Key {
    Key {
        service: "org.example.App".into(),
        path: DEFAULT_PATH.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(service: &str, path: &str) -> Option<Key> {
        Some(Key {
            service: service.into(),
            path: path.into(),
        })
    }

    #[test]
    fn every_registration_form_is_understood() {
        let bus = "org.kde.StatusNotifierItem-12-1";
        assert_eq!(registration(bus, ":1.9"), key(bus, DEFAULT_PATH));
        assert_eq!(registration("/org/a/b", ":1.9"), key(":1.9", "/org/a/b"));
        assert_eq!(registration(":1.5/org/a", ""), key(":1.5", "/org/a"));
        assert_eq!(registration("", ":1.9"), None);
        assert_eq!(registration("not a name", ":1.9"), None);
        assert_eq!(registration("/bad//path", ":1.9"), None);
    }

    #[test]
    fn an_item_is_named_and_shows_its_attention_icon() {
        let owned = |value: Value<'static>| OwnedValue::try_from(value).unwrap();
        let properties = HashMap::from([
            ("Id".to_owned(), owned("example".into())),
            ("Title".to_owned(), owned("".into())),
            ("Status".to_owned(), owned("NeedsAttention".into())),
            ("IconName".to_owned(), owned("calm".into())),
            ("AttentionIconName".to_owned(), owned("urgent".into())),
        ]);
        let live = live(test_key(), ":1.1".into(), properties);
        assert_eq!(live.item.name, "example");
        assert_eq!(live.item.picture.name, "urgent");
        assert!(!live.passive && live.menu.is_none());
    }

    #[test]
    fn labels_keep_the_tooltip_below_the_title() {
        assert_eq!(
            label("Sync", "Sync\n3 files left", "s"),
            "Sync\n3 files left"
        );
        assert_eq!(label("", "Connected\nHome", "vpn"), "Connected\nHome");
        assert_eq!(label("", "", "vpn"), "vpn");
        assert_eq!(label("", "", ""), "Tray app");
    }
}
