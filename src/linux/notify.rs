//! The desktop notification service (org.freedesktop.Notifications). ShellWiz
//! takes the name only while no other desktop service owns it.
use crate::themed_icon::{scaled, themed_icon};
use eframe::egui;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Sender},
    },
    time::{Duration, Instant},
};
use zbus::{
    blocking::{Connection, MessageIterator, connection::Builder, fdo::DBusProxy},
    fdo::RequestNameFlags,
    zvariant::OwnedValue,
};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// Limits that keep a flood of notifications small in memory.
const MAX_NOTES: usize = 40;
pub const MAX_BANNERS: usize = 3;
const MAX_APP: usize = 60;
const MAX_TITLE: usize = 200;
const MAX_BODY: usize = 1000;
const MAX_ACTIONS: usize = 4;
const MAX_KEY: usize = 100;
const MAX_IMAGE_EDGE: i32 = 1024;
const SHOWN_FOR: Duration = Duration::from_secs(6);

pub const EXPIRED: u32 = 1;
pub const DISMISSED: u32 = 2;
pub const CLOSED: u32 = 3;

#[derive(Debug, PartialEq, Eq)]
pub enum Signal {
    Closed(u32, u32),
    Action(u32, String),
}

#[derive(Clone, Default)]
pub struct Note {
    pub id: u32,
    pub order: u64,
    pub app: String,
    pub title: String,
    pub body: String,
    pub time: String,
    pub picture: Option<Arc<egui::ColorImage>>,
    pub texture: Option<egui::TextureHandle>,
    /// Buttons as (key, label), without the default action.
    pub actions: Vec<(String, String)>,
    pub default_action: bool,
    pub critical: bool,
    /// Shown once and not kept in the history.
    pub transient: bool,
    /// Stays after one of its actions was used.
    pub resident: bool,
    /// Set while a pop-up is on screen.
    pub banner: Option<Banner>,
}

#[derive(Clone, Copy)]
pub struct Banner {
    /// Time still to show. None stays until closed.
    pub left: Option<Duration>,
}

#[derive(Default)]
pub struct Inbox {
    /// Newest first.
    pub notes: Vec<Note>,
    last_id: u32,
    pub do_not_disturb: bool,
    /// The last egui pass that drew the history.
    pub panel_pass: Option<u64>,
    pub hovered: Option<u32>,
    pub ticked: Option<Instant>,
}

impl Inbox {
    /// Adds or replaces a note and returns its id.
    pub fn push(&mut self, mut note: Note, replaces: u32) -> (u32, Vec<Signal>) {
        let mut signals = Vec::new();
        note.id = if replaces != 0 {
            replaces
        } else {
            loop {
                self.last_id = self.last_id.wrapping_add(1).max(1);
                if !self.notes.iter().any(|n| n.id == self.last_id) {
                    break self.last_id;
                }
            }
        };
        let id = note.id;
        self.notes.retain(|old| old.id != id);
        if self.do_not_disturb && !note.critical {
            note.banner = None;
            if note.transient {
                signals.push(Signal::Closed(id, EXPIRED));
                return (id, signals);
            }
        }
        self.notes.insert(0, note);
        let extra: Vec<u32> = self
            .notes
            .iter()
            .filter(|n| n.banner.is_some())
            .skip(MAX_BANNERS)
            .map(|n| n.id)
            .collect();
        signals.extend(extra.into_iter().filter_map(|id| self.retire(id)));
        while self.notes.len() > MAX_NOTES {
            if let Some(old) = self.notes.pop() {
                signals.push(Signal::Closed(old.id, EXPIRED));
            }
        }
        (id, signals)
    }

    pub fn remove(&mut self, id: u32, reason: u32) -> Option<Signal> {
        let at = self.notes.iter().position(|n| n.id == id)?;
        self.notes.remove(at);
        Some(Signal::Closed(id, reason))
    }

    pub fn clear(&mut self) -> Vec<Signal> {
        self.notes
            .drain(..)
            .map(|n| Signal::Closed(n.id, DISMISSED))
            .collect()
    }

    /// The person chose an action.
    pub fn invoke(&mut self, id: u32, key: &str) -> Vec<Signal> {
        let Some(note) = self.notes.iter_mut().find(|n| n.id == id) else {
            return Vec::new();
        };
        let mut signals = vec![Signal::Action(id, key.to_owned())];
        if note.resident {
            note.banner = None;
        } else {
            signals.extend(self.remove(id, DISMISSED));
        }
        signals
    }

    /// Takes a pop-up down. The note stays in the history unless transient.
    pub fn retire(&mut self, id: u32) -> Option<Signal> {
        let note = self.notes.iter_mut().find(|n| n.id == id)?;
        note.banner = None;
        if note.transient {
            return self.remove(id, EXPIRED);
        }
        None
    }
}

pub fn inbox() -> MutexGuard<'static, Inbox> {
    static INBOX: OnceLock<Mutex<Inbox>> = OnceLock::new();
    INBOX
        .get_or_init(|| {
            Mutex::new(Inbox {
                do_not_disturb: quiet_marker().is_some_and(|marker| marker.exists()),
                ..Default::default()
            })
        })
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// This file exists while the person does not want to be disturbed, so the
/// choice is still there after signing in again.
fn quiet_marker() -> Option<PathBuf> {
    Some(shellwiz::settings_dir()?.join("do-not-disturb"))
}

/// Keeps the choice for the next sign-in.
pub fn remember_quiet(on: bool) -> Result<(), String> {
    let failed = |error| format!("The choice could not be saved. {error}");
    let marker = quiet_marker().ok_or("There is no folder for settings.")?;
    if on {
        if let Some(folder) = marker.parent() {
            std::fs::create_dir_all(folder).map_err(failed)?;
        }
        return std::fs::write(marker, "").map_err(failed);
    }
    match std::fs::remove_file(marker) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(failed(error)),
        _ => Ok(()),
    }
}

pub fn do_not_disturb() -> bool {
    inbox().do_not_disturb
}

pub fn set_do_not_disturb(on: bool) -> Result<(), String> {
    inbox().do_not_disturb = on;
    remember_quiet(on)
}

/// Orders ShellWiz's own messages and app notifications in one list.
pub fn order() -> u64 {
    static ORDER: AtomicU64 = AtomicU64::new(0);
    ORDER.fetch_add(1, Ordering::Relaxed)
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
    DBusProxy::new(&connection)?.add_match_rule(
        zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender("org.freedesktop.DBus")?
            .member("NameOwnerChanged")?
            .arg(0, NAME)?
            .build(),
    )?;
    // Queued behind a desktop that already serves it, and handed over if that
    // one leaves. A desktop that starts later may take it back.
    connection.request_name_with_flags(NAME, RequestNameFlags::AllowReplacement.into())?;
    let emitter = connection.clone();
    std::thread::Builder::new()
        .name("notification-signals".into())
        .spawn(move || {
            for signal in signals {
                let _ = match signal {
                    Signal::Closed(id, reason) => emitter.emit_signal(
                        None::<&str>,
                        PATH,
                        NAME,
                        "NotificationClosed",
                        &(id, reason),
                    ),
                    Signal::Action(id, key) => {
                        emitter.emit_signal(None::<&str>, PATH, NAME, "ActionInvoked", &(id, key))
                    }
                };
            }
        })?;
    watch(&connection, changes, &ctx)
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
        if message
            .header()
            .member()
            .is_some_and(|m| m.as_str() == "NameOwnerChanged")
        {
            update();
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
    ) -> u32 {
        let note = note(
            app_name,
            app_icon,
            summary,
            body,
            &actions,
            &mut hints,
            expire_timeout,
        );
        let (id, signals) = inbox().push(note, replaces_id);
        send(signals);
        self.0.request_repaint_of(egui::ViewportId::ROOT);
        id
    }

    fn close_notification(&self, id: u32) {
        let signal = inbox().remove(id, CLOSED);
        send(signal);
        self.0.request_repaint_of(egui::ViewportId::ROOT);
    }

    fn get_capabilities(&self) -> Vec<&str> {
        vec![
            "actions",
            "body",
            "body-markup",
            "icon-static",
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
    let critical = hints
        .get("urgency")
        .and_then(|value| value.downcast_ref::<u8>().ok())
        == Some(2);
    let entry = hints
        .get("desktop-entry")
        .and_then(|value| value.downcast_ref::<&str>().ok())
        .map(|name| cut(name, MAX_APP))
        .unwrap_or_default();
    let picture = picture(hints, app_icon, &entry);
    let mut buttons = Vec::new();
    let mut default_action = false;
    for pair in actions.as_chunks::<2>().0 {
        let [key, label] = pair;
        if key.len() > MAX_KEY {
            continue;
        }
        if key == "default" {
            default_action = true;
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
        picture: picture.map(Arc::new),
        actions: buttons,
        default_action,
        critical,
        transient,
        resident,
        banner: Some(Banner {
            left: shown_for(expire, critical),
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

/// The picture sent with a notification, then its file or the app's icon.
/// Only local files are read.
fn picture(
    hints: &mut HashMap<String, OwnedValue>,
    app_icon: &str,
    entry: &str,
) -> Option<egui::ColorImage> {
    let sent = ["image-data", "image_data", "icon_data"]
        .iter()
        .find_map(|name| image_data(hints.remove(*name)?));
    if sent.is_some() {
        return sent;
    }
    let path = ["image-path", "image_path"]
        .iter()
        .find_map(|name| hints.get(*name)?.downcast_ref::<&str>().ok());
    [path.unwrap_or_default(), app_icon, entry]
        .into_iter()
        .find_map(|name| match name.strip_prefix("file://") {
            Some(file) => themed_icon(file_path(file)?.to_str()?, None),
            None => themed_icon(name, None),
        })
}

type ImageData = (i32, i32, i32, bool, i32, i32, Vec<u8>);

fn image_data(value: OwnedValue) -> Option<egui::ColorImage> {
    let (width, height, stride, alpha, bits, channels, data) = ImageData::try_from(value).ok()?;
    let side = 1..=MAX_IMAGE_EDGE;
    if bits != 8 || channels != if alpha { 4 } else { 3 } {
        return None;
    }
    if !side.contains(&width) || !side.contains(&height) {
        return None;
    }
    let (width, height, channels) = (width as usize, height as usize, channels as usize);
    let stride = usize::try_from(stride)
        .ok()
        .filter(|&s| s >= width * channels)?;
    let needed = stride
        .checked_mul(height - 1)?
        .checked_add(width * channels)?;
    if data.len() < needed {
        return None;
    }
    let mut rgba = Vec::with_capacity(width * height * 4);
    for row in data.chunks(stride).take(height) {
        for pixel in row[..width * channels].chunks_exact(channels) {
            rgba.extend_from_slice(&pixel[..3]);
            rgba.push(pixel.get(3).copied().unwrap_or(255));
        }
    }
    Some(scaled(image::RgbaImage::from_raw(
        width as u32,
        height as u32,
        rgba,
    )?))
}

/// The path of a `file://` address on this computer.
fn file_path(address: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let path = address.strip_prefix("localhost").unwrap_or(address);
    if !path.starts_with('/') {
        return None;
    }
    let mut bytes = Vec::new();
    let mut rest = path.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        let escaped = (first == b'%')
            .then(|| tail.get(..2))
            .flatten()
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        match escaped {
            Some(byte) => {
                bytes.push(byte);
                rest = &tail[2..];
            }
            None => {
                bytes.push(first);
                rest = tail;
            }
        }
    }
    Some(std::ffi::OsString::from_vec(bytes).into())
}

/// The allowed body markup as plain text. Anything else stays as written.
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    // Longer bodies are cut anyway, so stop early.
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if out.len() > MAX_BODY * 4 {
            break;
        }
        if c == '<'
            && let Some(end) = rest.find('>')
            && let Some(replacement) = tag(&rest[1..end])
        {
            out.push_str(&replacement);
            rest = &rest[end + 1..];
        } else if c == '&'
            && let Some((value, length)) = entity(rest)
        {
            out.push(value);
            rest = &rest[length..];
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// What a known tag is replaced with. None when it is not markup.
fn tag(inner: &str) -> Option<String> {
    let name = inner
        .trim_start_matches('/')
        .split([' ', '\n', '/'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match name.as_str() {
        "b" | "i" | "u" | "a" => Some(String::new()),
        "br" => Some("\n".into()),
        "img" => Some(
            inner
                .split_once("alt=\"")
                .and_then(|(_, rest)| rest.split_once('"'))
                .map(|(alt, _)| alt.to_owned())
                .unwrap_or_default(),
        ),
        _ => None,
    }
}

fn entity(text: &str) -> Option<(char, usize)> {
    let end = text.bytes().take(12).position(|b| b == b';')?;
    let value = match &text[1..end] {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        number => {
            let digits = number.strip_prefix('#')?;
            let code = match digits.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => digits.parse(),
            };
            char::from_u32(code.ok()?).filter(|c| !c.is_control() || *c == '\n')?
        }
    };
    Some((value, end + 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::Value;

    fn shown(transient: bool) -> Note {
        Note {
            transient,
            banner: Some(Banner { left: None }),
            ..Default::default()
        }
    }

    #[test]
    fn markup_is_removed_and_other_text_stays() {
        assert_eq!(
            plain("<b>Done</b> &amp; <a href=\"https://example.com\">read</a><br/>x"),
            "Done & read\nx"
        );
        assert_eq!(
            plain("a < b > c & d &bogus; &#65;"),
            "a < b > c & d &bogus; A"
        );
        assert_eq!(
            plain("<img src=\"http://example.com/x\" alt=\"Map\"/>"),
            "Map"
        );
        assert_eq!(plain("<script>no</script>"), "<script>no</script>");
    }

    #[test]
    fn replacing_keeps_one_note_and_its_id() {
        let mut inbox = Inbox::default();
        let (first, _) = inbox.push(shown(false), 0);
        let (again, _) = inbox.push(shown(false), first);
        assert_eq!((first, again, inbox.notes.len()), (1, 1, 1));
        assert_eq!(inbox.push(shown(false), 0).0, 2);
    }

    #[test]
    fn a_flood_stays_small_and_tells_the_apps() {
        let mut inbox = Inbox::default();
        let mut closed = 0;
        for _ in 0..100 {
            closed += inbox.push(shown(false), 0).1.len();
        }
        assert_eq!((inbox.notes.len(), closed), (MAX_NOTES, 100 - MAX_NOTES));
        assert_eq!(
            inbox.notes.iter().filter(|n| n.banner.is_some()).count(),
            MAX_BANNERS
        );
    }

    #[test]
    fn actions_close_a_note_unless_it_is_resident() {
        let mut inbox = Inbox::default();
        let (id, _) = inbox.push(shown(false), 0);
        assert_eq!(
            inbox.invoke(id, "open"),
            [
                Signal::Action(id, "open".into()),
                Signal::Closed(id, DISMISSED)
            ]
        );
        let (id, _) = inbox.push(
            Note {
                resident: true,
                ..shown(false)
            },
            0,
        );
        assert_eq!(inbox.invoke(id, "open").len(), 1);
        assert_eq!(inbox.notes.len(), 1);
    }

    #[test]
    fn do_not_disturb_and_transient_notes() {
        let mut inbox = Inbox::default();
        let (id, _) = inbox.push(shown(true), 0);
        assert_eq!(inbox.retire(id), Some(Signal::Closed(id, EXPIRED)));
        inbox.do_not_disturb = true;
        assert_eq!(inbox.push(shown(true), 0).1.len(), 1);
        assert!(inbox.notes.is_empty());
        inbox.push(shown(false), 0);
        assert!(inbox.notes[0].banner.is_none());
    }

    #[test]
    fn hints_and_actions_are_read_within_limits() {
        let owned = |value: Value<'static>| OwnedValue::try_from(value).unwrap();
        let mut hints = HashMap::from([
            ("urgency".to_owned(), owned(2u8.into())),
            (
                "image-data".to_owned(),
                owned(Value::from((
                    1i32,
                    2i32,
                    4i32,
                    false,
                    8i32,
                    3i32,
                    vec![9u8; 7],
                ))),
            ),
        ]);
        let actions: Vec<String> = ["default", "", "a", "A", "b", "B", "odd"]
            .map(String::from)
            .into();
        let note = note("App", "", &"x".repeat(500), "", &actions, &mut hints, -1);
        assert!(note.critical && note.default_action);
        assert_eq!(note.actions.len(), 2);
        assert_eq!(note.title.len(), MAX_TITLE);
        assert_eq!(note.picture.unwrap().size, [1, 2]);
        assert_eq!(note.banner.unwrap().left, None);
        assert_eq!(shown_for(-1, false), Some(SHOWN_FOR));
        assert_eq!(shown_for(10, false), Some(Duration::from_secs(1)));
    }

    #[test]
    fn only_local_files_are_named() {
        assert_eq!(file_path("/a%20b.png"), Some("/a b.png".into()));
        assert_eq!(file_path("otherhost/x.png"), None);
    }
}
