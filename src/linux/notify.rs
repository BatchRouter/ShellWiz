//! The desktop notification service (org.freedesktop.Notifications). ShellWiz
//! takes the name only while no other desktop service owns it.
#[path = "notify/inbox.rs"]
mod inbox;
#[path = "notify/markup.rs"]
mod markup;
#[path = "notify/picture.rs"]
mod picture;
#[path = "notify/quiet.rs"]
mod quiet;
#[path = "notify/screen.rs"]
mod screen;

pub use inbox::{Banner, DISMISSED, Heard, Inbox, MAX_REPLY, Note, Signal};
pub use markup::plain;
pub use quiet::{Quiet, problem, save};
pub use screen::filled;

use crate::sounds::{self, Event};
use eframe::egui;
use inbox::CLOSED;
use quiet::Moment;
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Sender},
    },
    time::Duration,
};
use zbus::{
    blocking::{Connection, MessageIterator, connection::Builder, fdo::DBusProxy},
    fdo::RequestNameFlags,
    message::Header,
    zvariant::OwnedValue,
};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const BUS: &str = "org.freedesktop.DBus";
const MAX_APP: usize = 60;
const MAX_TITLE: usize = 200;
const MAX_BODY: usize = 1000;
const MAX_ACTIONS: usize = 4;
const MAX_KEY: usize = 100;
const MAX_HINT: usize = 80;
const SHOWN_FOR: Duration = Duration::from_secs(6);
const REPLY_ACTION: &str = "inline-reply";

pub fn inbox() -> MutexGuard<'static, Inbox> {
    static INBOX: OnceLock<Mutex<Inbox>> = OnceLock::new();
    INBOX
        .get_or_init(|| {
            let quiet = shellwiz::settings_dir().map(|folder| quiet::read(&folder));
            Mutex::new(Inbox {
                quiet: quiet.unwrap_or_default(),
                ..Default::default()
            })
        })
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Whether so many pop-ups are up that they need more than the room of a panel.
pub fn tall_stack() -> bool {
    inbox().notes.iter().filter(|n| n.banner.is_some()).count() > 3
}

/// Whether the line above the pop-ups was clicked since the last call.
pub fn take_more_asked() -> bool {
    std::mem::take(&mut inbox().more_asked)
}

/// The choices for quiet mode as they are now.
pub fn quiet_choices() -> Quiet {
    inbox().quiet.clone()
}

/// A notification of our own that stays until somebody closes it. `urgency` 2
/// also pops up in quiet mode.
pub fn post(
    app: &str,
    title: &str,
    body: &str,
    urgency: u8,
    actions: &[(&str, &str)],
    own: Option<Heard>,
) -> u32 {
    let ask_screen = inbox().quiet.fullscreen;
    let time = shellwiz::native::local_time();
    let now = Moment {
        minute: time.hour * 60 + time.minute,
        fills_screen: ask_screen && screen::filled(),
    };
    let actions = actions.iter();
    let note = Note {
        order: order(),
        app: app.into(),
        title: cut(title, MAX_TITLE),
        body: cut(body, MAX_BODY),
        time: crate::clock::text().0,
        actions: actions
            .map(|(key, label)| ((*key).into(), (*label).into()))
            .collect(),
        urgency,
        banner: Some(Banner::default()),
        own,
        ..Default::default()
    };
    let (id, signals) = inbox().push(note, 0, now);
    send(signals);
    id
}

/// Whether a note is still there.
pub fn there(id: u32) -> bool {
    inbox().notes.iter().any(|note| note.id == id)
}

/// Changes the choices for quiet mode and keeps them.
pub fn change_quiet(change: impl FnOnce(&mut Quiet)) {
    let mut inbox = inbox();
    change(&mut inbox.quiet);
    save(inbox.quiet.clone());
}

/// Orders ShellWiz's own messages and app notifications in one list.
pub fn order() -> u64 {
    static ORDER: AtomicU64 = AtomicU64::new(0);
    ORDER.fetch_add(1, Ordering::Relaxed)
}

/// A notification for those who may not touch it.
pub struct Arrived {
    pub app: String,
    pub title: String,
    pub body: String,
}

/// What arrived after this moment and is still there, the newest first. In
/// quiet mode only what would pop up.
pub fn since(order: u64) -> Vec<Arrived> {
    let time = shellwiz::native::local_time();
    let now = Moment {
        minute: time.hour * 60 + time.minute,
        fills_screen: false,
    };
    arrived(&inbox(), order, now)
}

fn arrived(inbox: &Inbox, order: u64, now: Moment) -> Vec<Arrived> {
    let notes = inbox.notes.iter().filter(|note| {
        note.order > order && quiet::shows_banner(now, &inbox.quiet, note.urgency, &note.app)
    });
    notes
        .map(|note| Arrived {
            app: note.app.clone(),
            title: note.title.clone(),
            body: note.body.clone(),
        })
        .collect()
}

static SERVING: AtomicBool = AtomicBool::new(false);
static SIGNALS: OnceLock<Sender<Signal>> = OnceLock::new();

/// Whether app notifications arrive here.
pub fn serving() -> bool {
    SERVING.load(Ordering::Acquire)
}

/// Tells apps what happened, without waiting on the bus.
pub fn send(signals: impl IntoIterator<Item = Signal>) {
    if let Some(sender) = SIGNALS.get() {
        for signal in signals {
            let _ = sender.send(signal);
        }
    }
}

pub fn start(ctx: &egui::Context) {
    let ctx = ctx.clone();
    let _ = std::thread::Builder::new()
        .name("notifications".into())
        .spawn(move || {
            if run(ctx).is_err() {
                eprintln!("ShellWiz: app notifications are unavailable on this session bus.");
            }
        });
}

fn run(ctx: egui::Context) -> zbus::Result<()> {
    let connection = Builder::session()?
        .method_timeout(Duration::from_secs(2))
        .serve_at(PATH, Service(ctx.clone()))?
        .build()?;
    let (sender, signals) = mpsc::channel();
    let _ = SIGNALS.set(sender);
    let changes = MessageIterator::from(&connection);
    let owners = || {
        zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender(BUS)?
            .member("NameOwnerChanged")
    };
    let bus = DBusProxy::new(&connection)?;
    bus.add_match_rule(owners()?.arg(0, NAME)?.build())?;
    // Every name that loses its owner, to know which senders have left.
    bus.add_match_rule(owners()?.arg(2, "")?.build())?;
    // Queued behind a desktop that already serves it, and handed over if that
    // one leaves. A desktop that starts later may take it back.
    connection.request_name_with_flags(NAME, RequestNameFlags::AllowReplacement.into())?;
    let emitter = connection.clone();
    std::thread::Builder::new()
        .name("notification-signals".into())
        .spawn(move || {
            for signal in signals {
                let _ = emit(&emitter, signal);
            }
        })?;
    watch(&connection, changes, &ctx)
}

fn emit(connection: &Connection, signal: Signal) -> zbus::Result<()> {
    let to_all = None::<&str>;
    match signal {
        Signal::Closed(id, reason) => {
            connection.emit_signal(to_all, PATH, NAME, "NotificationClosed", &(id, reason))
        }
        Signal::Action(id, key) => {
            connection.emit_signal(to_all, PATH, NAME, "ActionInvoked", &(id, key))
        }
        Signal::Reply(sender, id, text) => connection.emit_signal(
            Some(sender.as_str()),
            PATH,
            NAME,
            "NotificationReplied",
            &(id, text),
        ),
    }
}

fn watch(
    connection: &Connection,
    changes: MessageIterator,
    ctx: &egui::Context,
) -> zbus::Result<()> {
    let bus = DBusProxy::new(connection)?;
    let own = connection.unique_name().map(|name| name.to_string());
    let update = || {
        let owner = NAME
            .try_into()
            .ok()
            .and_then(|name| bus.get_name_owner(name).ok())
            .map(|owner| owner.to_string());
        SERVING.store(owner.is_some() && owner == own, Ordering::Release);
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    };
    update();
    for message in changes.flatten() {
        let header = message.header();
        // Only the bus itself may say who has left.
        if header.sender().is_none_or(|sender| sender.as_str() != BUS)
            || header
                .member()
                .is_none_or(|member| member.as_str() != "NameOwnerChanged")
        {
            continue;
        }
        let Ok((name, _, owner)) = message.body().deserialize::<(String, String, String)>() else {
            continue;
        };
        if name == NAME {
            update();
        }
        if owner.is_empty() && inbox().left(&name) {
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
    }
    Ok(())
}

struct Service(egui::Context);

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Service {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        app_icon: &str,
        summary: &str,
        body: &str,
        actions: Vec<String>,
        mut hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
        #[zbus(header)] header: Header<'_>,
    ) -> u32 {
        let silent = hints
            .get("suppress-sound")
            .is_some_and(|value| value.downcast_ref::<bool>().unwrap_or_default());
        let mut note = note(
            app_name,
            app_icon,
            summary,
            body,
            &actions,
            &mut hints,
            expire_timeout,
        );
        note.sender = header.sender().map(ToString::to_string).unwrap_or_default();
        let (saw, ask_screen) = {
            let mut inbox = inbox();
            let saw = inbox.quiet.saw(&note.app);
            (saw.then(|| inbox.quiet.clone()), inbox.quiet.fullscreen)
        };
        if let Some(choices) = saw {
            save(choices);
        }
        let time = shellwiz::native::local_time();
        let now = Moment {
            minute: time.hour * 60 + time.minute,
            fills_screen: ask_screen && screen::filled(),
        };
        let heard = !silent && quiet::shows_banner(now, &inbox().quiet, note.urgency, &note.app);
        let event = if note.urgency < 2 {
            Event::Message
        } else {
            Event::Warning
        };
        let (id, signals) = inbox().push(note, replaces_id, now);
        send(signals);
        // Whoever shows notifications plays their sound as well.
        if heard {
            sounds::play(event);
        }
        self.0.request_repaint_of(egui::ViewportId::ROOT);
        id
    }

    fn close_notification(&self, id: u32) -> zbus::fdo::Result<()> {
        let signal = inbox().remove(id, CLOSED);
        if signal.is_none() {
            // The standard asks for an error without a text.
            return Err(zbus::fdo::Error::Failed(String::new()));
        }
        send(signal);
        self.0.request_repaint_of(egui::ViewportId::ROOT);
        Ok(())
    }

    fn get_capabilities(&self) -> Vec<&str> {
        vec![
            "actions",
            "body",
            "body-markup",
            "icon-static",
            REPLY_ACTION,
            "persistence",
        ]
    }

    fn get_server_information(&self) -> (&str, &str, &str, &str) {
        ("ShellWiz", "BatchRouter", env!("CARGO_PKG_VERSION"), "1.2")
    }
}

fn cut(text: &str, most: usize) -> String {
    text.trim().chars().take(most).collect()
}

fn note(
    app: &str,
    app_icon: &str,
    summary: &str,
    body: &str,
    actions: &[String],
    hints: &mut HashMap<String, OwnedValue>,
    expire: i32,
) -> Note {
    let flag = |name: &str| {
        hints.get(name).is_some_and(|value| {
            value
                .downcast_ref::<bool>()
                .unwrap_or_else(|_| value.downcast_ref::<i32>().is_ok_and(|n| n != 0))
        })
    };
    let (transient, resident) = (flag("transient"), flag("resident"));
    let urgency = hints
        .get("urgency")
        .and_then(|value| value.downcast_ref::<u8>().ok())
        .unwrap_or(1);
    let entry = hints
        .get("desktop-entry")
        .and_then(|value| value.downcast_ref::<&str>().ok())
        .map(|name| cut(name, MAX_APP))
        .unwrap_or_default();
    let mut reply = hints
        .get("x-kde-reply-placeholder-text")
        .and_then(|value| value.downcast_ref::<&str>().ok())
        .map(|hint| cut(hint, MAX_HINT));
    let picture = picture::picture(hints);
    let icon = picture::icon(app_icon, &entry);
    let mut buttons = Vec::new();
    let mut default_action = false;
    for pair in actions.as_chunks::<2>().0 {
        let [key, label] = pair;
        if key.len() > MAX_KEY {
            continue;
        }
        if key == "default" {
            default_action = true;
        } else if key == REPLY_ACTION {
            reply.get_or_insert_default();
        } else if buttons.len() < MAX_ACTIONS && !label.trim().is_empty() {
            buttons.push((key.clone(), cut(label, 40)));
        }
    }
    let app = cut(app, MAX_APP);
    Note {
        order: order(),
        app: if app.is_empty() { entry } else { app },
        title: cut(&plain(summary), MAX_TITLE),
        body: cut(&plain(body), MAX_BODY),
        time: crate::clock::text().0,
        icon: icon.map(Arc::new),
        picture: picture.map(Arc::new),
        reply,
        actions: buttons,
        default_action,
        urgency,
        transient,
        resident,
        banner: Some(Banner {
            left: shown_for(expire, urgency >= 2),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Critical notifications stay until someone closes them.
fn shown_for(expire: i32, critical: bool) -> Option<Duration> {
    match expire {
        _ if critical => None,
        0 => None,
        ..0 => Some(SHOWN_FOR),
        ms => Some(Duration::from_millis(ms.clamp(1000, 60_000) as u64)),
    }
}

#[cfg(test)]
#[path = "notify/tests.rs"]
mod tests;
