//! What a finger on the keys does: keys that stay down, keys that repeat and
//! the long press. Times are in seconds. Nothing here talks to the system.

use super::{
    accents,
    layout::{Key, Kind, Layout, MODIFIERS, Modifier},
};

/// Before a held key repeats, or shows its accents.
pub const LONG: f64 = 0.45;
const BETWEEN: f64 = 0.04;

/// A modifier after a tap, and after the next one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stays {
    #[default]
    Up,
    /// For one key.
    Once,
    /// Until it is pressed again.
    Locked,
}

/// What goes to the app in use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Send {
    /// One key with these held, pressed and let go at once, so nothing can
    /// stay down in another app.
    Stroke { code: u8, held: Vec<Modifier> },
    /// A sign that no key of this layout has.
    Text(char),
}

#[derive(Debug)]
struct Down {
    key: Key,
    since: f64,
    /// When it goes out again. Letters with accents do not repeat.
    next: Option<f64>,
    accents: Vec<char>,
    shown: bool,
}

#[derive(Debug, Default)]
pub struct Presses {
    held: [Stays; 5],
    down: Option<Down>,
}

impl Presses {
    pub fn stays(&self, modifier: Modifier) -> Stays {
        self.held[modifier as usize]
    }

    /// The accents on show and the key they belong to.
    pub fn offered(&self) -> Option<(Key, &[char])> {
        let down = self.down.as_ref().filter(|down| down.shown)?;
        Some((down.key, &down.accents))
    }

    pub fn down(&self) -> Option<Key> {
        self.down.as_ref().map(|down| down.key)
    }

    fn active(&self) -> Vec<Modifier> {
        let all = MODIFIERS.into_iter();
        all.filter(|m| self.stays(*m) != Stays::Up).collect()
    }

    /// Lets go of those that were for one key.
    fn used(&mut self) {
        for stays in &mut self.held {
            if *stays == Stays::Once {
                *stays = Stays::Up;
            }
        }
    }

    fn stroke(&mut self, code: u8) -> Send {
        let held = self.active();
        self.used();
        Send::Stroke { code, held }
    }

    /// A finger came down on a key.
    pub fn press(&mut self, key: Key, layout: &Layout, now: f64) -> Option<Send> {
        if let Kind::Held(modifier) = key.kind {
            let stays = &mut self.held[modifier as usize];
            *stays = match stays {
                Stays::Up => Stays::Once,
                Stays::Once => Stays::Locked,
                Stays::Locked => Stays::Up,
            };
            return None;
        }
        if key.kind == Kind::Hide {
            return None;
        }
        let marks = layout.marks(key.code);
        let level = usize::from(self.stays(Modifier::Shift) != Stays::Up);
        // Accents are for writing, not for shortcuts.
        let plain = self.active().iter().all(|m| *m == Modifier::Shift);
        let letter = marks[level].or(marks[0]).filter(|_| plain);
        let accents = letter.filter(|_| key.kind == Kind::Sign);
        let accents = accents.map_or_else(Vec::new, accents::of);
        // With accents it is not known yet what is meant.
        let now_send = accents.is_empty().then(|| self.stroke(key.code));
        self.down = Some(Down {
            key,
            since: now,
            next: accents.is_empty().then_some(now + LONG),
            accents,
            shown: false,
        });
        // A repeat has the same keys held as the first stroke.
        now_send
    }

    /// Time passes while a key is held. Says what to send and when to look
    /// again, if at all.
    pub fn tick(&mut self, now: f64, repeated: &[Modifier]) -> (Option<Send>, Option<f64>) {
        let Some(down) = &mut self.down else {
            return (None, None);
        };
        if let Some(next) = down.next {
            if now < next {
                return (None, Some(next - now));
            }
            down.next = Some(now + BETWEEN);
            let code = down.key.code;
            let held = repeated.to_vec();
            return (Some(Send::Stroke { code, held }), Some(BETWEEN));
        }
        if down.shown {
            return (None, None);
        }
        let left = down.since + LONG - now;
        down.shown = left <= 0.;
        (None, (left > 0.).then_some(left))
    }

    /// The finger went up, on one of the offered accents or elsewhere.
    pub fn release(&mut self, chosen: Option<usize>) -> Option<Send> {
        let down = self.down.take()?;
        if down.next.is_some() {
            return None;
        }
        if down.shown
            && let Some(accent) = chosen.and_then(|index| down.accents.get(index))
        {
            self.used();
            return Some(Send::Text(*accent));
        }
        Some(self.stroke(down.key.code))
    }

    /// Nothing stays down when the keys go away.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}
