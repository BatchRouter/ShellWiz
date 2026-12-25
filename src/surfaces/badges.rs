//! Counts and progress that apps report for their icon, and which apps have a
//! music player. Apps are told apart by their desktop file.
use super::*;
use crate::bar_edge::Dock;
use std::sync::{Arc, Mutex, MutexGuard, mpsc::Receiver};
use std::time::Duration;

#[cfg(target_os = "linux")]
#[path = "../linux/launcher_entry.rs"]
mod native;

/// An app that reports all the time still changes the bar only this often.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const GAP: Duration = Duration::from_millis(100);
/// Far more than there are apps, so that a broken sender cannot fill memory.
const MOST: usize = 64;
const MAX_ID: usize = 200;
const SCHEME: &str = "application://";

/// One value of a report.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Field {
    Count(i64),
    CountVisible(bool),
    Progress(f64),
    ProgressVisible(bool),
    Urgent(bool),
}

#[derive(Clone, Copy, Default)]
struct Raw {
    count: i64,
    count_visible: bool,
    progress: f64,
    progress_visible: bool,
    urgent: bool,
}

impl Raw {
    fn set(&mut self, field: Field) {
        match field {
            Field::Count(count) => self.count = count,
            Field::CountVisible(shown) => self.count_visible = shown,
            Field::Progress(part) if part.is_finite() => self.progress = part.clamp(0.0, 1.0),
            Field::Progress(_) => {}
            Field::ProgressVisible(shown) => self.progress_visible = shown,
            Field::Urgent(urgent) => self.urgent = urgent,
        }
    }
}

/// What to show on one app.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct Badge {
    pub(crate) count: Option<i64>,
    pub(crate) progress: Option<f32>,
    pub(crate) urgent: bool,
}

#[derive(Clone)]
struct Report {
    sender: String,
    app: String,
    raw: Raw,
}

#[derive(Clone, Default)]
pub(crate) struct Store {
    /// The newest report is last.
    reports: Vec<Report>,
    /// The bus name of each music player and its desktop file.
    players: Vec<(String, String)>,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
impl Store {
    pub(crate) fn report(&mut self, sender: &str, uri: &str, fields: &[Field]) {
        let Some(app) = uri.strip_prefix(SCHEME) else {
            return;
        };
        if app.is_empty() || app.len() > MAX_ID {
            return;
        }
        let known = self
            .reports
            .iter()
            .position(|report| report.sender == sender && report.app == app);
        let mut report = match known {
            Some(at) => self.reports.remove(at),
            None if self.reports.len() >= MOST => return,
            None => Report {
                sender: sender.to_owned(),
                app: app.to_owned(),
                raw: Raw::default(),
            },
        };
        for &field in fields {
            report.raw.set(field);
        }
        self.reports.push(report);
    }

    pub(crate) fn player(&mut self, name: &str, desktop: &str) {
        self.players.retain(|(known, _)| known != name);
        if !desktop.is_empty() && desktop.len() <= MAX_ID && self.players.len() < MOST {
            self.players
                .push((name.to_owned(), format!("{desktop}.desktop")));
        }
    }

    /// Takes away what a name that left the bus had. True if there was any.
    pub(crate) fn left(&mut self, name: &str) -> bool {
        let before = self.reports.len() + self.players.len();
        self.reports.retain(|report| report.sender != name);
        self.players.retain(|(known, _)| known != name);
        before != self.reports.len() + self.players.len()
    }

    /// `ids` are the desktop files of one button.
    pub(crate) fn badge(&self, ids: &[&str]) -> Badge {
        let Some(report) = self
            .reports
            .iter()
            .rev()
            .find(|report| ids.contains(&report.app.as_str()))
        else {
            return Badge::default();
        };
        let raw = report.raw;
        Badge {
            count: (raw.count_visible && raw.count > 0).then_some(raw.count),
            progress: raw.progress_visible.then_some(raw.progress as f32),
            urgent: raw.urgent,
        }
    }

    pub(crate) fn has_player(&self, ids: &[&str]) -> bool {
        self.players
            .iter()
            .any(|(_, id)| ids.contains(&id.as_str()))
    }

    fn urgent(&self) -> bool {
        self.reports.iter().any(|report| report.raw.urgent)
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
static LATEST: Mutex<Option<Store>> = Mutex::new(None);
static SHOWN: Mutex<Option<Arc<Store>>> = Mutex::new(None);

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(|error| error.into_inner())
}

/// What the bar shows now.
pub(crate) fn shown() -> Arc<Store> {
    lock(&SHOWN).clone().unwrap_or_default()
}

pub(super) fn urgent() -> bool {
    lock(&SHOWN).as_ref().is_some_and(|store| store.urgent())
}

/// Passes changes on, at most once in each `gap`. Changes that arrive in
/// between are passed on together at the end of it.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn publish_each(wake: &Receiver<()>, gap: Duration, mut publish: impl FnMut()) {
    while wake.recv().is_ok() {
        publish();
        std::thread::sleep(gap);
    }
}

/// Starts listening, once.
pub(super) fn start(ctx: &egui::Context) {
    static STARTED: std::sync::Once = std::sync::Once::new();
    // Tests draw the bar without asking this computer anything.
    if cfg!(test) {
        return;
    }
    STARTED.call_once(|| {
        #[cfg(target_os = "linux")]
        native::start(ctx.clone());
        #[cfg(not(target_os = "linux"))]
        let _ = ctx;
    });
}

/// The desktop files of a button: that of its pin and those of its windows.
pub(super) fn ids<'a>(app: &BarApp<'a>) -> Vec<&'a str> {
    let pin = app.pin.map(|pin| pin.path.as_path());
    let windows = app.windows.iter().filter_map(|task| {
        let path = task.package.as_ref()?;
        Some(std::path::Path::new(path))
    });
    pin.into_iter()
        .chain(windows)
        .filter_map(|path| path.file_name()?.to_str())
        .collect()
}

/// The look of a button that wants attention.
pub(super) fn paint_urgent(painter: &Painter, rect: Rect) {
    let color = painter.ctx().global_style().visuals.warn_fg_color;
    panel(painter, rect, 8.0, color.gamma_multiply(0.28), color);
}

/// The count at the upper right corner of the icon.
pub(super) fn paint_count(painter: &Painter, icon: Rect, count: i64) {
    let label = count_label(count);
    let width = 8.0 + 6.0 * label.len() as f32;
    let width = width.max(15.0);
    let center = icon.right_top() + vec2(-2.0, 3.0);
    let pill = Rect::from_center_size(center, vec2(width, 15.0));
    painter.rect(
        pill,
        7.5,
        colors().accent,
        Stroke::new(1.0_f32, colors().bg),
        StrokeKind::Outside,
    );
    painter.text(
        center,
        Align2::CENTER_CENTER,
        label,
        fonts::font(painter.ctx(), 9.5, fonts::HEADING),
        colors().bg,
    );
}

fn count_label(count: i64) -> String {
    if count > 99 {
        "99+".to_owned()
    } else {
        count.to_string()
    }
}

/// A thin bar on the side of the button that is at the screen edge.
pub(super) fn paint_progress(painter: &Painter, rect: Rect, part: f32, dock: Dock) {
    let middle = dock.along(rect.center());
    let track = dock.line(rect, middle, dock.length(rect) - 12.0, 1.0, 3.0);
    painter.rect_filled(track, 1.5, colors().line);
    let mut done = track;
    if dock.vertical() {
        done.set_height(track.height() * part);
    } else {
        done.set_width(track.width() * part);
    }
    painter.rect_filled(done, 1.5, colors().accent);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{atomic::AtomicUsize, atomic::Ordering, mpsc};

    const MAIL: &str = "application://mail.desktop";

    fn count(number: i64) -> [Field; 2] {
        [Field::Count(number), Field::CountVisible(true)]
    }

    #[test]
    fn a_count_goes_with_its_sender_and_two_apps_keep_their_own() {
        let mut store = Store::default();
        store.report(":1.1", MAIL, &count(3));
        store.report(":1.2", "application://files.desktop", &count(7));
        assert_eq!(store.badge(&["mail.desktop"]).count, Some(3));
        assert_eq!(store.badge(&["files.desktop"]).count, Some(7));
        assert!(store.left(":1.1"));
        assert_eq!(store.badge(&["mail.desktop"]), Badge::default());
        assert_eq!(store.badge(&["files.desktop"]).count, Some(7));
        assert!(!store.left(":1.1"));
    }

    #[test]
    fn a_report_changes_only_what_it_names() {
        let mut store = Store::default();
        store.report(":1.1", MAIL, &count(3));
        let half = [Field::Progress(0.5), Field::ProgressVisible(true)];
        store.report(":1.1", MAIL, &half);
        let badge = store.badge(&["mail.desktop"]);
        assert_eq!((badge.count, badge.progress), (Some(3), Some(0.5)));
        store.report(":1.1", MAIL, &[Field::CountVisible(false)]);
        assert_eq!(store.badge(&["mail.desktop"]).count, None);
        for nothing in [0, -4] {
            store.report(":1.1", MAIL, &count(nothing));
            assert_eq!(store.badge(&["mail.desktop"]).count, None);
        }
    }

    #[test]
    fn progress_stays_between_nothing_and_all() {
        let mut store = Store::default();
        store.report(":1.1", MAIL, &[Field::ProgressVisible(true)]);
        for (said, shown) in [(2.5, 1.0), (-1.0, 0.0), (0.25, 0.25), (f64::NAN, 0.25)] {
            store.report(":1.1", MAIL, &[Field::Progress(said)]);
            assert_eq!(store.badge(&["mail.desktop"]).progress, Some(shown));
        }
    }

    #[test]
    fn strange_senders_change_nothing() {
        let mut store = Store::default();
        store.report(":1.1", "mail.desktop", &count(3));
        store.report(":1.1", SCHEME, &count(3));
        store.report(":1.1", &format!("{SCHEME}{}", "a".repeat(500)), &count(3));
        assert!(store.reports.is_empty());
        for number in 0..MOST + 9 {
            store.report(":1.1", &format!("{SCHEME}{number}.desktop"), &count(1));
        }
        assert_eq!(store.reports.len(), MOST);
    }

    #[test]
    fn a_player_is_known_until_it_leaves() {
        let mut store = Store::default();
        store.player("org.mpris.MediaPlayer2.tune", "tune");
        assert!(store.has_player(&["tune.desktop"]));
        assert!(!store.has_player(&["mail.desktop"]));
        assert!(store.left("org.mpris.MediaPlayer2.tune"));
        assert!(!store.has_player(&["tune.desktop"]));
    }

    #[test]
    fn counts_above_99_are_cut_short() {
        assert_eq!(count_label(99), "99");
        assert_eq!(count_label(100), "99+");
    }

    #[test]
    fn a_thousand_changes_pass_at_most_ten_times_a_second() {
        let (wake, woken) = mpsc::sync_channel(1);
        let passed = Arc::new(AtomicUsize::new(0));
        let counter = passed.clone();
        let publisher = std::thread::spawn(move || {
            publish_each(&woken, GAP, || {
                counter.fetch_add(1, Ordering::Relaxed);
            });
        });
        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_millis(350) {
            let _ = wake.try_send(());
            std::thread::sleep(Duration::from_micros(200));
        }
        drop(wake);
        publisher.join().unwrap();
        let most = start.elapsed().as_millis() / GAP.as_millis() + 2;
        let passed = passed.load(Ordering::Relaxed) as u128;
        assert!((2..=most).contains(&passed), "{passed}");
    }
}
