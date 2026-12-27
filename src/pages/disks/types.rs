//! The drives of a computer as plain data, the same for every system.

/// What is on a part, as far as the system can tell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Content {
    Files,
    Swap,
    /// Encrypted and not opened.
    Locked,
    /// Encrypted and opened. What is inside sits on top of it.
    Open,
    /// The list of parts of a whole drive, or a part that only holds others.
    Table,
    /// A piece of a volume that spans several parts or drives.
    Member,
    #[default]
    Empty,
}

/// Something that holds data: a whole drive, a part of one, or a layer on top.
#[derive(Clone, Debug, Default)]
pub struct Block {
    /// How the system's service knows it.
    pub object: String,
    /// The kernel's name, such as `sda1`. `on` refers to it.
    pub name: String,
    /// The drive it is on. Layers on top belong to no drive of their own.
    pub drive: Option<String>,
    pub size: u64,
    /// What it sits on.
    pub on: Vec<String>,
    /// A layer such as an opened encrypted part, which must sit on something.
    pub layered: bool,
    pub content: Content,
    pub fs: String,
    pub label: String,
    pub uuid: String,
    /// An image file that is used like a drive. It sits on what holds the file.
    pub image: bool,
    /// The number of a part.
    pub part: Option<u32>,
    /// Where it is open.
    pub mounts: Vec<String>,
    /// Where it is opened when the computer starts, or `swap`.
    pub starts: Vec<String>,
    pub swapping: bool,
    /// Used and total bytes of the file system.
    pub used: Option<(u64, u64)>,
    pub can_mount: bool,
    /// The system says people need not see it.
    pub hidden: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    BuiltIn,
    Usb,
    Card,
    Image,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Health {
    pub failing: bool,
    pub celsius: Option<i32>,
    pub hours: Option<u64>,
    /// Percent left of a running self test.
    pub testing: Option<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct Drive {
    pub id: String,
    pub name: String,
    pub serial: String,
    pub wwn: String,
    pub size: u64,
    pub kind: Kind,
    /// Changes when another card or disc is put in.
    pub media: u64,
    pub power_off: bool,
    pub ejectable: bool,
    pub health: Option<Health>,
}

#[derive(Clone, Debug, Default)]
pub struct Disks {
    pub drives: Vec<Drive>,
    pub blocks: Vec<Block>,
    /// Some folder of the system is on something that is not in `blocks`.
    pub lost: bool,
}

impl Disks {
    pub fn block(&self, name: &str) -> Option<&Block> {
        self.blocks.iter().find(|block| block.name == name)
    }

    pub fn drive(&self, id: &str) -> Option<&Drive> {
        self.drives.iter().find(|drive| drive.id == id)
    }

    /// The blocks that sit directly on this one.
    pub fn above<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Block> {
        let on = move |block: &&Block| block.on.iter().any(|below| below == name);
        self.blocks.iter().filter(on)
    }

    /// Everything on a drive with how deep it sits: first the parts, and after
    /// each part what is on top of it.
    pub fn parts<'a>(&'a self, drive: &str) -> Vec<(&'a Block, usize)> {
        let mut own: Vec<_> = self
            .blocks
            .iter()
            .filter(|block| block.drive.as_deref() == Some(drive) && !block.layered)
            .collect();
        own.sort_by_key(|block| (block.part, block.name.as_str()));
        let mut found = Vec::new();
        for block in own {
            self.add(block, 0, &mut found);
        }
        found
    }

    fn add<'a>(&'a self, block: &'a Block, depth: usize, found: &mut Vec<(&'a Block, usize)>) {
        if found.iter().any(|(known, _)| known.name == block.name) {
            return;
        }
        found.push((block, depth));
        let layers = self
            .blocks
            .iter()
            .filter(|above| above.layered && above.on.contains(&block.name));
        for above in layers {
            self.add(above, depth + 1, found);
        }
    }
}

/// The password of an encrypted part. It is overwritten when it goes away and
/// cannot be printed.
pub struct Password(String);

/// Room for the longest one, so typing never leaves a copy behind by growing.
const ROOM: usize = 512;
pub const MOST_LETTERS: usize = 120;

impl Default for Password {
    fn default() -> Self {
        Self(String::with_capacity(ROOM))
    }
}

impl Password {
    /// For the text box.
    pub fn buffer(&mut self) -> &mut String {
        &mut self.0
    }

    pub fn text(&self) -> &str {
        &self.0
    }
}

impl Drop for Password {
    fn drop(&mut self) {
        // SAFETY: zero bytes are valid UTF-8, and the length stays within the
        // capacity, so nothing moves.
        let bytes = unsafe { self.0.as_mut_vec() };
        bytes.resize(bytes.capacity(), 0);
        bytes.fill(0);
        std::hint::black_box(&*bytes);
    }
}

/// What a freshly erased part is made for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Portable {
    Linux,
    Everywhere,
}

impl Portable {
    pub fn label(self) -> &'static str {
        match self {
            Self::Linux => "For Linux only",
            Self::Everywhere => "For Windows, Mac and Linux",
        }
    }

    pub fn fs(self) -> &'static str {
        match self {
            Self::Linux => "ext4",
            Self::Everywhere => "exfat",
        }
    }
}

/// Something the person asked for. Parts are meant by their kernel name.
pub enum What {
    Connect(String),
    Disconnect(String),
    Lock(String),
    Unlock(String, Password),
    Rename(String, String),
    AtStart(String, bool),
    Eject,
    CheckHealth,
    /// One part, or the whole drive.
    Format(Option<String>, Portable),
}
