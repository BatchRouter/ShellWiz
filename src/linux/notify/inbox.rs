//! The notifications that are kept, and what apps are told about them.
use super::quiet::{Moment, Quiet, shows_banner};
use eframe::egui;
use std::{
    collections::{HashSet, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};

/// Limits that keep a flood of notifications small in memory.
pub const MAX_NOTES: usize = 40;
pub const MAX_REPLY: usize = 1000;
/// Apps that left just before their notification was handled.
const MAX_LEFT: usize = 256;

pub const EXPIRED: u32 = 1;
pub const DISMISSED: u32 = 2;
pub const CLOSED: u32 = 3;
/// Dropped to make room: neither the person nor the app closed it.
pub const DROPPED: u32 = 4;

#[derive(Debug, PartialEq, Eq)]
pub enum Signal {
    Closed(u32, u32),
    Action(u32, String),
    /// Goes only to the sender, named first, because it carries typed text.
    Reply(String, u32, String),
}

/// Hears which button of a note of our own was chosen.
pub type Heard = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Clone, Default)]
pub struct Note {
    pub id: u32,
    pub order: u64,
    /// The sender's own name on the bus.
    pub sender: String,
    /// The sender has left, so nobody would hear an action or a reply.
    pub gone: bool,
    pub app: String,
    pub title: String,
    pub body: String,
    pub time: String,
    pub icon: Option<Arc<egui::ColorImage>>,
    pub picture: Option<Arc<egui::ColorImage>>,
    pub icon_texture: Option<egui::TextureHandle>,
    pub texture: Option<egui::TextureHandle>,
    /// Buttons as (key, label), without the default action and the reply.
    pub actions: Vec<(String, String)>,
    pub default_action: bool,
    /// The hint for the reply field, when the app takes replies.
    pub reply: Option<String>,
    /// What has been typed as a reply.
    pub draft: String,
    pub urgency: u8,
    /// Shown once and not kept in the history.
    pub transient: bool,
    /// Stays after one of its actions was used.
    pub resident: bool,
    /// Set while a pop-up is on screen.
    pub banner: Option<Banner>,
    /// Set on our own notes: their buttons are heard here and not on the bus.
    pub own: Option<Heard>,
}

impl Note {
    pub fn critical(&self) -> bool {
        self.urgency >= 2
    }

    /// The buttons that still reach the app.
    pub fn live_actions(&self) -> &[(String, String)] {
        if self.gone { &[] } else { &self.actions }
    }

    pub fn opens(&self) -> bool {
        self.default_action && !self.gone
    }
}

#[derive(Clone, Copy, Default)]
pub struct Banner {
    /// Time still to show. None stays until closed.
    pub left: Option<Duration>,
    /// When the time was last counted.
    pub counted: Option<Instant>,
    /// Has slid in.
    pub shown: bool,
    /// As last drawn, 0 before that.
    pub height: f32,
    /// How far it is dragged sideways, and where this drag began.
    pub drag: f32,
    pub from: f32,
    pub grabbed: bool,
    /// Counts the drags that ended, so each one moves on its own.
    pub lets_go: u32,
    /// Was thrown away and is leaving.
    pub away: bool,
}

#[derive(Default)]
pub struct Inbox {
    /// Newest first.
    pub notes: Vec<Note>,
    pub last_id: u32,
    pub quiet: Quiet,
    pub left: VecDeque<String>,
    /// Groups in the list that show all their notifications.
    pub open: HashSet<(bool, String)>,
    /// The last egui pass that drew the history.
    pub panel_pass: Option<u64>,
    /// The pointer is on the pop-ups.
    pub held: bool,
    /// The "more" line was clicked.
    pub more_asked: bool,
}

impl Inbox {
    /// Adds or replaces a note and returns its id.
    pub fn push(&mut self, mut note: Note, replaces: u32, now: Moment) -> (u32, Vec<Signal>) {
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
        note.gone = self.left.contains(&note.sender);
        if let Some(at) = self.notes.iter().position(|old| old.id == id) {
            let old = self.notes.remove(at);
            // A new message must not take away a half written answer, but
            // another sender must never receive it.
            if old.sender == note.sender {
                note.draft = old.draft;
            }
        }
        if !shows_banner(now, &self.quiet, note.urgency, &note.app) {
            note.banner = None;
        }
        if note.banner.is_none() && note.transient {
            signals.push(Signal::Closed(id, EXPIRED));
            return (id, signals);
        }
        self.notes.insert(0, note);
        while self.notes.len() > MAX_NOTES {
            if let Some(old) = self.notes.pop() {
                signals.push(Signal::Closed(old.id, DROPPED));
            }
        }
        (id, signals)
    }

    pub fn remove(&mut self, id: u32, reason: u32) -> Option<Signal> {
        let at = self.notes.iter().position(|n| n.id == id)?;
        self.notes.remove(at);
        Some(Signal::Closed(id, reason))
    }

    /// The person cleared these.
    pub fn dismiss(&mut self, ids: &[u32]) -> Vec<Signal> {
        ids.iter()
            .filter_map(|&id| self.remove(id, DISMISSED))
            .collect()
    }

    pub fn clear(&mut self) -> Vec<Signal> {
        self.open.clear();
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
        let offered = if key == "default" {
            note.opens()
        } else {
            note.live_actions().iter().any(|(known, _)| known == key)
        };
        if !offered {
            return Vec::new();
        }
        if let Some(own) = note.own.clone() {
            own(key);
            self.notes.retain(|note| note.id != id);
            return Vec::new();
        }
        let mut signals = vec![Signal::Action(id, key.to_owned())];
        signals.extend(self.used(id));
        signals
    }

    /// Sends what was typed to the app.
    pub fn reply(&mut self, id: u32) -> Vec<Signal> {
        let Some(note) = self.notes.iter_mut().find(|n| n.id == id) else {
            return Vec::new();
        };
        if note.gone || note.reply.is_none() || note.draft.trim().is_empty() {
            return Vec::new();
        }
        let text = std::mem::take(&mut note.draft);
        let text = text.trim().chars().take(MAX_REPLY).collect();
        let mut signals = vec![Signal::Reply(note.sender.clone(), id, text)];
        signals.extend(self.used(id));
        signals
    }

    /// Takes down a note that was answered, unless it asked to stay.
    fn used(&mut self, id: u32) -> Option<Signal> {
        let note = self.notes.iter_mut().find(|n| n.id == id)?;
        if note.resident {
            note.banner = None;
            return None;
        }
        self.remove(id, DISMISSED)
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

    /// A program left the bus. Returns whether one of the notes was its own.
    pub fn left(&mut self, sender: &str) -> bool {
        self.left.push_back(sender.to_owned());
        if self.left.len() > MAX_LEFT {
            self.left.pop_front();
        }
        let mut changed = false;
        for note in self.notes.iter_mut().filter(|n| n.sender == sender) {
            note.gone = true;
            note.draft.clear();
            changed = true;
        }
        changed
    }
}
