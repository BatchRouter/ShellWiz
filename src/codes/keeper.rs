//! What was typed, as far as a code needs it. The window manager builds this
//! file too, so it needs nothing but the standard library.
//!
//! The characters are only here, never more of them than the longest code, and
//! they are overwritten as soon as they can no longer become one.

use std::{
    fmt,
    time::{Duration, Instant},
};

/// The longest code there can be.
pub const LONGEST: usize = 32;
/// Without a key for this long, what was typed is forgotten.
pub const PATIENCE: Duration = Duration::from_secs(5);

/// What one press of a key means for the codes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Stroke {
    Char(char),
    Back,
    /// A dead key with the mark it stands for.
    Dead(char),
    /// The compose key.
    #[cfg_attr(windows, allow(dead_code))]
    Compose,
    /// The cursor may be somewhere else now, or nothing is known about what
    /// the key did.
    Break,
    /// Shift and other keys that type nothing.
    Nothing,
}

/// The stroke of a key with this X11 symbol. `letter` is what the symbol types,
/// and `chord` says that Ctrl, Alt or Super is held.
#[cfg(target_os = "linux")]
pub fn stroke(symbol: u32, letter: Option<char>, chord: bool) -> Stroke {
    match symbol {
        // Shift to Hyper, Num Lock, and the keys for more levels and groups.
        0xffe1..=0xffee | 0xff7f | 0xfe01..=0xfe13 | 0xff7e => Stroke::Nothing,
        _ if chord => Stroke::Break,
        0xff08 => Stroke::Back,
        0xff20 => Stroke::Compose,
        0xfe50 => Stroke::Dead('`'),
        0xfe51 => Stroke::Dead('´'),
        0xfe52 => Stroke::Dead('^'),
        0xfe53 => Stroke::Dead('~'),
        0xfe57 => Stroke::Dead('¨'),
        0xfe58 => Stroke::Dead('°'),
        // Other dead keys make letters that cannot be told from here.
        _ if (0xfe50..=0xfe93).contains(&symbol) => Stroke::Compose,
        _ => match letter {
            Some(letter) if !letter.is_control() => Stroke::Char(letter),
            _ => Stroke::Break,
        },
    }
}

/// The letter that a dead key and the next key make together.
fn composed(mark: char, letter: char) -> Option<char> {
    let (plain, marked) = match mark {
        '´' => ("aeiouyAEIOUY", "áéíóúýÁÉÍÓÚÝ"),
        '`' => ("aeiouAEIOU", "àèìòùÀÈÌÒÙ"),
        '^' => ("aeiouAEIOU", "âêîôûÂÊÎÔÛ"),
        '¨' => ("aeiouyAEIOUY", "äëïöüÿÄËÏÖÜŸ"),
        '~' => ("anoANO", "ãñõÃÑÕ"),
        '°' => ("aA", "åÅ"),
        _ => return None,
    };
    if letter == ' ' {
        return Some(mark);
    }
    let at = plain.chars().position(|one| one == letter)?;
    marked.chars().nth(at)
}

#[derive(Clone, Copy, Default)]
struct Typed {
    letter: char,
    /// A letter or a digit was right before it.
    in_word: bool,
}

/// The codes and the last characters. `Debug` shows neither.
#[derive(Default)]
pub struct Keeper {
    codes: Vec<Vec<char>>,
    longest: usize,
    typed: [Typed; LONGEST],
    len: usize,
    /// Whether what was before the first kept character is a letter or a digit.
    before: bool,
    dead: Option<char>,
    /// The next keys make something unknown, until a space.
    blind: bool,
    last: Option<Instant>,
    /// The key that is down, and since when.
    down: Option<(u32, Instant)>,
}

impl fmt::Debug for Keeper {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("Keeper(..)")
    }
}

impl Keeper {
    pub fn new<'a>(codes: impl IntoIterator<Item = &'a str>) -> Self {
        let codes: Vec<Vec<char>> = codes
            .into_iter()
            .map(|code| code.chars().collect())
            .collect();
        let longest = codes.iter().map(Vec::len).max().unwrap_or(0);
        Self {
            codes,
            longest: longest.min(LONGEST),
            ..Self::default()
        }
    }

    /// Takes a key that was pressed. Gives the number of the code that is now
    /// complete, and forgets everything when there is one.
    pub fn press(&mut self, stroke: Stroke, now: Instant) -> Option<usize> {
        self.tick(now);
        if stroke == Stroke::Nothing {
            return None;
        }
        self.last = Some(now);
        match stroke {
            Stroke::Char(letter) => return self.letter(letter),
            Stroke::Back => self.back(),
            Stroke::Dead(mark) if !self.blind => {
                // Twice the same dead key types its mark.
                match self.dead.take() {
                    Some(first) if first == mark => return self.push(mark),
                    Some(_) => self.blind = true,
                    None => self.dead = Some(mark),
                }
            }
            Stroke::Compose => {
                self.dead = None;
                self.blind = true;
            }
            Stroke::Break => self.wipe(),
            Stroke::Dead(_) | Stroke::Nothing => {}
        }
        None
    }

    /// `press` for a key with a number, where `release` follows. An app repeats
    /// a held key by itself, which is not seen here, so after `repeats` of
    /// holding one, what is kept no longer matches what the app got.
    #[cfg_attr(windows, allow(dead_code, reason = "Windows tells of every repeat"))]
    pub fn key(
        &mut self,
        key: u32,
        stroke: Stroke,
        repeats: Duration,
        now: Instant,
    ) -> Option<usize> {
        if stroke == Stroke::Nothing {
            return None;
        }
        self.held_long(repeats, now);
        let found = self.press(stroke, now);
        self.down = self.expires().map(|_| (key, now));
        found
    }

    #[cfg_attr(windows, allow(dead_code, reason = "Windows tells of every repeat"))]
    pub fn release(&mut self, key: u32, repeats: Duration, now: Instant) {
        if self.down.is_some_and(|(down, _)| down == key) {
            self.held_long(repeats, now);
            self.down = None;
        }
    }

    fn held_long(&mut self, repeats: Duration, now: Instant) {
        let long = |(_, since): (u32, Instant)| now.duration_since(since) >= repeats;
        if self.down.is_some_and(long) {
            self.wipe();
        }
    }

    fn letter(&mut self, letter: char) -> Option<usize> {
        if self.blind {
            if letter == ' ' {
                self.wipe();
            }
            return None;
        }
        let Some(mark) = self.dead.take() else {
            return self.push(letter);
        };
        match composed(mark, letter) {
            Some(made) => self.push(made),
            None => {
                self.blind = true;
                None
            }
        }
    }

    fn push(&mut self, letter: char) -> Option<usize> {
        if self.longest == 0 {
            return None;
        }
        let in_word = match self.len {
            0 => self.before,
            len => self.typed[len - 1].letter.is_alphanumeric(),
        };
        if self.len == self.longest {
            self.before = self.typed[0].letter.is_alphanumeric();
            self.typed.copy_within(1..self.len, 0);
            self.len -= 1;
        }
        self.typed[self.len] = Typed { letter, in_word };
        self.len += 1;
        let found = self.complete();
        if found.is_some() {
            self.wipe();
        }
        found
    }

    /// The longest code that ends here. One that starts with a letter or a
    /// digit does not count inside a word.
    fn complete(&self) -> Option<usize> {
        let typed = &self.typed[..self.len];
        let fits = |code: &[char]| {
            let Some(start) = typed.len().checked_sub(code.len()) else {
                return false;
            };
            let tail = &typed[start..];
            !code.is_empty()
                && tail
                    .iter()
                    .map(|typed| typed.letter)
                    .eq(code.iter().copied())
                && !(code[0].is_alphanumeric() && tail[0].in_word)
        };
        let codes = self.codes.iter().enumerate();
        let found = codes.filter(|(_, code)| fits(code));
        found.max_by_key(|(_, code)| code.len()).map(|(at, _)| at)
    }

    fn back(&mut self) {
        // It takes back a waiting dead key and nothing else.
        if self.dead.take().is_some() {
            return;
        }
        if self.blind || self.len == 0 {
            // What is before the cursor now is not known.
            self.wipe();
            return;
        }
        self.len -= 1;
        self.typed[self.len] = Typed::default();
    }

    /// Overwrites everything that was typed.
    pub fn wipe(&mut self) {
        self.typed.fill(Typed::default());
        // The compiler must not drop the line above as useless.
        std::hint::black_box(&mut self.typed);
        self.len = 0;
        self.before = false;
        self.dead = None;
        self.blind = false;
        self.last = None;
        self.down = None;
    }

    /// When to wipe, if anything is kept.
    pub fn expires(&self) -> Option<Instant> {
        let kept = self.len > 0 || self.dead.is_some() || self.blind;
        self.last.filter(|_| kept).map(|last| last + PATIENCE)
    }

    pub fn tick(&mut self, now: Instant) {
        if self.expires().is_some_and(|end| now >= end) {
            self.wipe();
        }
    }

    /// Whether nothing of what was typed is left.
    #[cfg(test)]
    pub fn empty(&self) -> bool {
        self.len == 0 && self.typed.iter().all(|typed| typed.letter == '\0')
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Types the text and gives the code that was completed last.
    fn typed(keeper: &mut Keeper, text: &str) -> Option<usize> {
        let now = Instant::now();
        let strokes = text.chars().map(Stroke::Char);
        strokes.fold(None, |found, stroke| keeper.press(stroke, now).or(found))
    }

    #[test]
    fn a_code_is_found_at_once_and_then_forgotten() {
        let mut keeper = Keeper::new([";mail", ";me"]);
        assert_eq!(typed(&mut keeper, "to ;mai"), None);
        assert_eq!(typed(&mut keeper, "l"), Some(0));
        assert!(keeper.empty());
        assert_eq!(typed(&mut keeper, ";me"), Some(1));
    }

    #[test]
    fn no_more_is_kept_than_the_longest_code() {
        let mut keeper = Keeper::new(["abc"]);
        typed(&mut keeper, "secret words");
        assert_eq!(keeper.len, 3);
        assert!(keeper.typed[3..].iter().all(|typed| typed.letter == '\0'));
    }

    #[test]
    fn a_code_of_letters_does_not_count_inside_a_word() {
        let mut keeper = Keeper::new(["omw", ";x"]);
        assert_eq!(typed(&mut keeper, "homw"), None);
        assert_eq!(typed(&mut keeper, "h.omw"), Some(0));
        assert_eq!(typed(&mut keeper, "a;x"), Some(1));
        // Also when the letter before has left the memory.
        assert_eq!(typed(&mut keeper, "xxxxxomw"), None);
    }

    #[test]
    fn the_longest_of_two_codes_wins() {
        let mut keeper = Keeper::new(["sig", ";sig"]);
        assert_eq!(typed(&mut keeper, ";sig"), Some(1));
        assert_eq!(typed(&mut keeper, " sig"), Some(0));
    }

    #[test]
    fn backspace_takes_back_one_character() {
        let mut keeper = Keeper::new([";mail"]);
        let now = Instant::now();
        typed(&mut keeper, ";mak");
        keeper.press(Stroke::Back, now);
        assert_eq!(typed(&mut keeper, "il"), Some(0));
    }

    #[test]
    fn other_alphabets_and_signs_work() {
        let mut keeper = Keeper::new(["привет", ";ñ", "δ@"]);
        assert_eq!(typed(&mut keeper, " привет"), Some(0));
        assert_eq!(typed(&mut keeper, ";ñ"), Some(1));
        assert_eq!(typed(&mut keeper, "δ@"), Some(2));
    }

    #[test]
    fn dead_keys_make_their_letter_and_compose_stops_until_a_space() {
        let mut keeper = Keeper::new([";é", "~x", "ae"]);
        let now = Instant::now();
        typed(&mut keeper, ";");
        keeper.press(Stroke::Dead('´'), now);
        assert_eq!(typed(&mut keeper, "e"), Some(0));
        keeper.press(Stroke::Dead('~'), now);
        assert_eq!(typed(&mut keeper, " x"), Some(1));
        keeper.press(Stroke::Compose, now);
        assert_eq!(typed(&mut keeper, "ae"), None);
        assert_eq!(typed(&mut keeper, " ae"), Some(2));
    }

    #[test]
    fn everything_is_wiped_by_a_break_and_after_five_seconds() {
        let mut keeper = Keeper::new([";mail"]);
        let start = Instant::now();
        typed(&mut keeper, ";ma");
        keeper.press(Stroke::Break, start);
        assert!(keeper.empty() && keeper.expires().is_none());
        assert_eq!(typed(&mut keeper, "il"), None);

        keeper.wipe();
        keeper.press(Stroke::Char(';'), start);
        assert_eq!(keeper.expires(), Some(start + PATIENCE));
        keeper.tick(start + PATIENCE);
        assert!(keeper.empty());
        // A key that types nothing does not keep it alive.
        keeper.press(Stroke::Char(';'), start);
        keeper.press(Stroke::Nothing, start + PATIENCE);
        assert!(keeper.empty());
    }

    #[test]
    fn a_held_key_that_repeats_forgets_everything() {
        let mut keeper = Keeper::new([";mail"]);
        let start = Instant::now();
        let after = Duration::from_millis(400);
        typed(&mut keeper, ";ma");
        let back = |keeper: &mut Keeper| keeper.key(22, Stroke::Back, after, start);
        back(&mut keeper);
        keeper.release(22, after, start + after / 2);
        assert!(!keeper.empty(), "a short press is one press");
        back(&mut keeper);
        keeper.release(22, after, start + after);
        assert!(keeper.empty());
        // Also when the next key comes before the held one is let go.
        keeper.key(47, Stroke::Char(';'), after, start);
        keeper.key(58, Stroke::Char('m'), after, start + after);
        assert_eq!(keeper.len, 1);
    }

    #[test]
    fn nothing_typed_shows_in_debug_output() {
        let mut keeper = Keeper::new([";mail"]);
        typed(&mut keeper, ";ma");
        assert_eq!(format!("{keeper:?}"), "Keeper(..)");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn symbols_become_strokes() {
        let of = |symbol, letter, chord| stroke(symbol, letter, chord);
        assert!(of(0x61, Some('a'), false) == Stroke::Char('a'));
        assert!(of(0x61, Some('a'), true) == Stroke::Break);
        assert!(of(0xffe1, None, true) == Stroke::Nothing);
        assert!(of(0xfe03, None, false) == Stroke::Nothing);
        assert!(of(0xff08, Some('\u{8}'), false) == Stroke::Back);
        assert!(of(0xfe51, None, false) == Stroke::Dead('´'));
        assert!(of(0xfe5b, None, false) == Stroke::Compose);
        // Arrows, Home, End, Enter, Escape, Tab and Delete.
        for key in [
            0xff51, 0xff54, 0xff50, 0xff57, 0xff0d, 0xff1b, 0xff09, 0xffff,
        ] {
            assert!(of(key, Some('\r'), false) == Stroke::Break, "{key:#x}");
            assert!(of(key, None, false) == Stroke::Break, "{key:#x}");
        }
    }
}
