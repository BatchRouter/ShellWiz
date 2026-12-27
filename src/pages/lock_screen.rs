//! When the screen locks, and what it shows.
#[path = "../linux/pages/lock_screen.rs"]
mod native;

use crate::center::{self, Job};
use crate::desktop::switch_row;
use crate::model::LockNotes;
use eframe::egui::{Align, ComboBox, Key, Ui};
use native::{Change, Delay, Status, Switch, Text, Timer};
use std::time::{Duration, Instant};
use wiz_ui::{Button, Icon, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "lock",
    title: "Lock screen",
    words: "screen saver password privacy timeout away",
    rows: &[],
    show: |ui, shown| {
        own_lock(ui, shown);
        shown.state::<LockScreen>().show(ui);
    },
};

/// With our window manager there is no other lock screen to choose.
fn own_lock(ui: &mut Ui, shown: &mut super::Shown<'_>) {
    if !crate::session::own() || crate::wm::ours::get().is_none() {
        return;
    }
    settings_card(ui, "New lock screen", None, |ui| {
        let own = &mut shown.model.appearance.own_lock;
        switch_row(ui, "Lock with the new lock screen", own);
        center::muted(
            ui,
            "Nobody outside the project has checked it yet. Without it, this desktop does not lock.",
        );
        if !shown.model.appearance.own_lock {
            return;
        }
        let song = &mut shown.model.appearance.lock_song;
        switch_row(ui, "Show the music that plays", song);
        let choices = ui.horizontal_wrapped(|ui| {
            ui.label("Notifications while locked");
            for (choice, name) in [
                (LockNotes::Nothing, "Nothing"),
                (LockNotes::Apps, "Only the app"),
                (LockNotes::Text, "App and text"),
            ] {
                let own = &mut shown.model.appearance.lock_notes;
                wiz_ui::radio_value(ui, own, choice, name);
            }
        });
        crate::mark::show(ui, "", "Notifications while locked", choices.response.rect);
    });
}

/// How long until the screen turns dark, and from then until it is locked, in
/// seconds. `None` is never. Then whether it is locked before sleep.
pub fn idle() -> (Option<u32>, Option<u32>, bool) {
    native::read().map_or((Some(600), Some(0), true), |status| idle_of(&status))
}

fn idle_of(status: &Status) -> (Option<u32>, Option<u32>, bool) {
    let seconds = |delay| {
        let mut timers = status.timers.iter();
        timers
            .find(|timer| timer.delay == delay)
            .map(|timer| timer.seconds)
    };
    let locks = status.switches.contains(&(Switch::Lock, true)) && !status.forbidden;
    let dark = seconds(Delay::Idle).filter(|seconds| *seconds > 0);
    let sleep = !status.switches.contains(&(Switch::LockOnSleep, false)) && !status.forbidden;
    (
        dark,
        locks.then(|| seconds(Delay::Lock).unwrap_or(0)),
        sleep,
    )
}

const READ_INTERVAL: Duration = Duration::from_secs(5);
const LONGEST_MESSAGE: usize = 200;
const IDLE_CHOICES: [u32; 8] = [60, 300, 600, 900, 1800, 2700, 3600, 0];
const LOCK_CHOICES: [u32; 9] = [0, 5, 15, 30, 60, 300, 600, 1800, 3600];
/// Formats as the desktop takes them, with what each one looks like.
const TIMES: [(&str, &str); 3] = [
    ("%H:%M", "14:05"),
    ("%H:%M:%S", "14:05:30"),
    ("%l:%M %p", "2:05 PM"),
];
const DATES: [(&str, &str); 4] = [
    ("%A %B %-e", "Thursday December 31"),
    ("%A %-e %B", "Thursday 31 December"),
    ("%-e %B %Y", "31 December 2026"),
    ("%Y-%m-%d", "2026-12-31"),
];
const SIZES: [u32; 9] = [10, 12, 14, 18, 24, 32, 48, 64, 96];

#[derive(Default)]
pub struct LockScreen {
    status: Option<Result<Status, String>>,
    read: Job<Result<Status, String>>,
    last_read: Option<Instant>,
    change: Job<Result<(), String>>,
    error: Option<String>,
    /// The message being typed.
    message: Option<String>,
    /// The rarely used choices are open.
    more: bool,
    /// A change failed, so the reason is scrolled into view.
    reveal: bool,
}

impl LockScreen {
    pub fn show(&mut self, ui: &mut Ui) {
        self.update(ui);
        let status = match &self.status {
            Some(Ok(status)) => status.clone(),
            Some(Err(error)) => return center::caution(ui, error),
            None => return center::waiting(ui, "Reading the lock screen settings"),
        };
        if std::mem::take(&mut self.reveal) {
            ui.scroll_to_cursor(Some(Align::TOP));
        }
        if let Some(error) = &self.error {
            center::failed(ui, error);
        }
        if status.forbidden {
            center::caution(ui, "Locking is turned off for this computer.");
        }
        let mut change = None;
        ui.add_enabled_ui(!self.change.busy(), |ui| {
            locking(ui, &status, &mut change);
            self.while_locked(ui, &status, &mut change);
            self.rare(ui, &status, &mut change);
        });
        if let Some(change) = change {
            self.error = None;
            self.change.start(ui, move || native::change(&change));
        }
    }

    fn update(&mut self, ui: &Ui) {
        if let Some(status) = self.read.finished() {
            self.status = Some(status);
        }
        if let Some(result) = self.change.finished() {
            if result.is_ok() {
                crate::session::share_idle();
                self.message = None;
            }
            self.reveal = result.is_err();
            self.error = result.err();
            self.last_read = None;
        }
        if !self.read.busy()
            && self
                .last_read
                .is_none_or(|last| last.elapsed() >= READ_INTERVAL)
        {
            self.last_read = Some(Instant::now());
            self.read.start(ui, native::read);
        }
        ui.ctx().request_repaint_after(READ_INTERVAL);
    }

    fn while_locked(&mut self, ui: &mut Ui, status: &Status, change: &mut Option<Change>) {
        let rows = [
            (Switch::Notifications, "Show notifications"),
            (Switch::MediaControls, "Allow music and volume controls"),
            (
                Switch::OtherUsers,
                "Let others sign in from the lock screen",
            ),
        ];
        let has = |wanted| status.switches.iter().any(|(each, _)| *each == wanted);
        if status.message.is_none() && !rows.iter().any(|(each, _)| has(*each)) {
            return;
        }
        settings_card(ui, "While locked", None, |ui| {
            for (each, label) in rows {
                switch(ui, status, each, label, change);
            }
            if let Some(saved) = &status.message {
                self.message(ui, saved, change);
                switch(
                    ui,
                    status,
                    Switch::AskMessage,
                    "Ask for a message when locking from the menu",
                    change,
                );
            }
        });
    }

    fn message(&mut self, ui: &mut Ui, saved: &str, change: &mut Option<Change>) {
        ui.label("Message on the locked screen");
        let mut text = self.message.clone().unwrap_or_else(|| saved.to_owned());
        let field = wiz_ui::text_edit(ui, &mut text)
            .char_limit(LONGEST_MESSAGE)
            .hint_text("Nothing is shown")
            .desired_width(ui.available_width().min(420.))
            .show(ui)
            .response;
        if field.changed() {
            self.message = Some(text.clone());
        }
        if text == saved {
            return;
        }
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        ui.horizontal(|ui| {
            if ui
                .add(Button::primary(Icon::Check, "Save message"))
                .clicked()
                || entered
            {
                *change = Some(Change::Text(Text::Message, text));
            }
            if ui.add(Button::quiet(Icon::Back, "Cancel")).clicked() {
                self.message = None;
            }
        });
    }
}

impl LockScreen {
    fn rare(&mut self, ui: &mut Ui, status: &Status, change: &mut Option<Change>) {
        let has = |wanted| status.switches.iter().any(|(each, _)| *each == wanted);
        if status.looks.is_empty() && !has(Switch::Clock) && !has(Switch::Shortcuts) {
            return;
        }
        settings_card(ui, "Look of the locked screen", None, |ui| {
            let pressed = center::more(ui, self.more, |ui| {
                switch(ui, status, Switch::Clock, "Show the clock", change);
                switch(ui, status, Switch::AlbumArt, "Show album pictures", change);
                switch(
                    ui,
                    status,
                    Switch::InfoPanel,
                    "Show notification and battery panel",
                    change,
                );
                switch(
                    ui,
                    status,
                    Switch::Floating,
                    "Let the clock and pictures move around",
                    change,
                );
                switch(
                    ui,
                    status,
                    Switch::Shortcuts,
                    "Allow keyboard shortcuts",
                    change,
                );
                switch(
                    ui,
                    status,
                    Switch::OwnFormats,
                    "Choose how time and date look",
                    change,
                );
                let own = status.switches.contains(&(Switch::OwnFormats, true));
                for (which, value) in &status.looks {
                    match which {
                        Text::TimeFormat if own => {
                            format(ui, "Time", *which, value, &TIMES, change)
                        }
                        Text::DateFormat if own => {
                            format(ui, "Date", *which, value, &DATES, change)
                        }
                        Text::TimeFont => size(ui, "Clock text size", *which, value, change),
                        Text::DateFont => size(ui, "Date text size", *which, value, change),
                        Text::MessageFont => size(ui, "Message text size", *which, value, change),
                        _ => {}
                    }
                }
            });
            if pressed {
                self.more = !self.more;
            }
        });
    }
}

fn format(
    ui: &mut Ui,
    label: &str,
    which: Text,
    value: &str,
    choices: &[(&str, &str)],
    change: &mut Option<Change>,
) {
    let mut chosen = value;
    let shown = choices
        .iter()
        .find(|(code, _)| *code == value)
        .map_or("Your own", |(_, example)| example);
    center::row(ui, label, "", |ui| {
        ComboBox::from_id_salt(label)
            .width(210.)
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for (code, example) in choices {
                    ui.selectable_value(&mut chosen, code, *example);
                }
            });
    });
    if chosen != value {
        *change = Some(Change::Text(which, chosen.to_owned()));
    }
}

/// A font such as `Ubuntu Bold 64` split before its size.
fn sized(font: &str) -> Option<(&str, u32)> {
    let (family, size) = font.rsplit_once(' ')?;
    Some((family, size.parse().ok()?))
}

/// Changes the size only and keeps the font.
fn size(ui: &mut Ui, label: &str, which: Text, font: &str, change: &mut Option<Change>) {
    let Some((family, current)) = sized(font) else {
        return;
    };
    let mut chosen = current;
    center::row(ui, label, "", |ui| {
        ComboBox::from_id_salt(label)
            .width(100.)
            .selected_text(chosen.to_string())
            .show_ui(ui, |ui| {
                for choice in SIZES {
                    ui.selectable_value(&mut chosen, choice, choice.to_string());
                }
            });
    });
    if chosen != current {
        *change = Some(Change::Text(which, format!("{family} {chosen}")));
    }
}

fn locking(ui: &mut Ui, status: &Status, change: &mut Option<Change>) {
    settings_card(ui, "Locking", None, |ui| {
        let idle = if status.blanks {
            "Turn the screen off after"
        } else {
            "Start the screen saver after"
        };
        let lock = if status.blanks {
            "Lock when the screen turns off"
        } else {
            "Lock when the screen saver starts"
        };
        for timer in status.timers.iter().filter(|t| t.delay == Delay::Idle) {
            delay(ui, idle, timer, change);
        }
        switch(ui, status, Switch::Lock, lock, change);
        if status.switches.contains(&(Switch::Lock, true)) {
            for timer in status.timers.iter().filter(|t| t.delay == Delay::Lock) {
                delay(ui, "Wait before locking", timer, change);
            }
        }
        switch(
            ui,
            status,
            Switch::LockOnSleep,
            "Lock before the computer sleeps",
            change,
        );
    });
}

/// Draws nothing when the desktop does not have the setting.
fn switch(ui: &mut Ui, status: &Status, wanted: Switch, label: &str, change: &mut Option<Change>) {
    if let Some((_, on)) = status.switches.iter().find(|(each, _)| *each == wanted) {
        let mut value = *on;
        crate::desktop::switch_row(ui, label, &mut value);
        if value != *on {
            *change = Some(Change::Switch(wanted, value));
        }
    }
}

fn delay(ui: &mut Ui, label: &str, timer: &Timer, change: &mut Option<Change>) {
    let mut seconds = timer.seconds;
    center::row(ui, label, "", |ui| {
        ComboBox::from_id_salt(label)
            .width(170.)
            .selected_text(words(timer.delay, seconds))
            .show_ui(ui, |ui| {
                for choice in choices(timer) {
                    ui.selectable_value(&mut seconds, choice, words(timer.delay, choice));
                }
            });
    });
    if seconds != timer.seconds {
        *change = Some(Change::Delay(timer.delay, seconds));
    }
}

/// The usual delays the setting allows.
fn choices(timer: &Timer) -> Vec<u32> {
    let all: &[u32] = match timer.delay {
        Delay::Idle => &IDLE_CHOICES,
        Delay::Lock => &LOCK_CHOICES,
    };
    let (low, high) = timer.limits;
    all.iter()
        .copied()
        .filter(|seconds| (low..=high).contains(seconds))
        .collect()
}

fn words(delay: Delay, seconds: u32) -> String {
    let (count, unit) = match seconds {
        0 if delay == Delay::Idle => return "Never".into(),
        0 => return "No wait".into(),
        s if s % 3600 == 0 => (s / 3600, "hour"),
        s if s % 60 == 0 => (s / 60, "minute"),
        s => (s, "second"),
    };
    format!("{count} {unit}{}", if count == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_idle_time_comes_from_the_settings() {
        let mut status = Status {
            switches: vec![(Switch::Lock, true)],
            timers: [(Delay::Idle, 300), (Delay::Lock, 60)]
                .map(|(delay, seconds)| Timer {
                    delay,
                    seconds,
                    limits: (0, 3600),
                })
                .into(),
            ..Status::default()
        };
        assert_eq!(idle_of(&status), (Some(300), Some(60), true));
        status.forbidden = true;
        assert_eq!(idle_of(&status), (Some(300), None, false));
        status.forbidden = false;
        status.timers[0].seconds = 0;
        assert_eq!(idle_of(&status), (None, Some(60), true));
        status.switches[0].1 = false;
        status.switches.push((Switch::LockOnSleep, false));
        assert_eq!(idle_of(&status), (None, None, false));
    }

    #[test]
    fn delays_read_as_words() {
        assert_eq!(words(Delay::Idle, 0), "Never");
        assert_eq!(words(Delay::Lock, 0), "No wait");
        assert_eq!(words(Delay::Lock, 60), "1 minute");
        assert_eq!(words(Delay::Idle, 2700), "45 minutes");
        assert_eq!(words(Delay::Idle, 7200), "2 hours");
        assert_eq!(words(Delay::Lock, 90), "90 seconds");
    }

    #[test]
    fn only_delays_the_setting_takes_are_offered() {
        let timer = Timer {
            delay: Delay::Idle,
            seconds: 300,
            limits: (60, 600),
        };
        assert_eq!(choices(&timer), [60, 300, 600]);
    }

    #[test]
    fn a_font_keeps_its_name_when_the_size_changes() {
        assert_eq!(sized("Ubuntu Bold 64"), Some(("Ubuntu Bold", 64)));
        assert_eq!(sized("Ubuntu"), None);
        assert_eq!(sized("Noto Sans"), None);
    }
}
