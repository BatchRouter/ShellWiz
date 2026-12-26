//! Where the keys are, and what is on them. The places are those of a usual
//! keyboard, by the number Linux has for each key. The letters come from the
//! person's own layout, so none of them are written here.

/// The signs of one key: plain, with Shift, with AltGr, with both.
pub type Marks = [Option<char>; 4];

/// What the system says about the keys, by their numbers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub keys: Vec<(u8, Marks)>,
}

impl Layout {
    pub fn marks(&self, code: u8) -> Marks {
        let found = self.keys.iter().find(|(own, _)| *own == code);
        found.map_or([None; 4], |(_, marks)| *marks)
    }

    /// Whether AltGr does anything.
    pub fn third(&self) -> bool {
        let mut signs = self.keys.iter();
        signs.any(|(_, marks)| marks[2].is_some() && marks[2] != marks[0])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modifier {
    Shift,
    Ctrl,
    Alt,
    Super,
    AltGr,
}

pub const MODIFIERS: [Modifier; 5] = [
    Modifier::Shift,
    Modifier::Ctrl,
    Modifier::Alt,
    Modifier::Super,
    Modifier::AltGr,
];

impl Modifier {
    /// The number of its key.
    pub const fn code(self) -> u8 {
        match self {
            Self::Shift => 42,
            Self::Ctrl => 29,
            Self::Alt => 56,
            Self::Super => 125,
            Self::AltGr => 100,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A key with signs from the layout.
    Sign,
    /// A key with a fixed name, such as Tab.
    Named(&'static str),
    Held(Modifier),
    Hide,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub kind: Kind,
    pub code: u8,
    /// How wide it is, where a letter is 1.
    pub width: f32,
}

const fn sign(code: u8) -> Key {
    Key {
        kind: Kind::Sign,
        code,
        width: 1.,
    }
}

const fn named(name: &'static str, code: u8, width: f32) -> Key {
    Key {
        kind: Kind::Named(name),
        code,
        width,
    }
}

const fn held(modifier: Modifier, width: f32) -> Key {
    Key {
        kind: Kind::Held(modifier),
        code: modifier.code(),
        width,
    }
}

const HIDE: Key = Key {
    kind: Kind::Hide,
    code: 0,
    width: 1.5,
};

/// The rows from the top. A key without a sign in this layout is left out, and
/// AltGr as well when it gives nothing.
pub fn rows(layout: &Layout) -> Vec<Vec<Key>> {
    let signs = |codes: &mut dyn Iterator<Item = u8>| -> Vec<Key> {
        let used = codes.filter(|code| layout.marks(*code)[0].is_some());
        used.map(sign).collect()
    };
    let between = |first: Key, middle: Vec<Key>, last: &[Key]| {
        let mut row = vec![first];
        row.extend(middle);
        row.extend_from_slice(last);
        row
    };
    let mut bottom = vec![
        held(Modifier::Ctrl, 1.5),
        held(Modifier::Super, 1.3),
        held(Modifier::Alt, 1.3),
        named("Space", 57, 5.),
    ];
    if layout.third() {
        bottom.push(held(Modifier::AltGr, 1.3));
    }
    bottom.extend([
        named("←", 105, 1.),
        named("↑", 103, 1.),
        named("↓", 108, 1.),
        named("→", 106, 1.),
        HIDE,
    ]);
    vec![
        between(
            named("Esc", 1, 1.3),
            signs(&mut std::iter::once(41).chain(2..=13)),
            &[named("Back", 14, 1.8)],
        ),
        between(named("Tab", 15, 1.6), signs(&mut (16..=27)), &[]),
        between(
            named("Del", 111, 1.8),
            signs(&mut (30..=40).chain([43])),
            &[named("Enter", 28, 2.)],
        ),
        between(
            held(Modifier::Shift, 1.6),
            signs(&mut std::iter::once(86).chain(44..=53)),
            &[held(Modifier::Shift, 1.9)],
        ),
        bottom,
    ]
}
