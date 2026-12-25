//! A short text, small enough to be an option.
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

const LONGEST: usize = 40;

/// Such as the time zone `Asia/Tokyo`, or none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Word {
    bytes: [u8; LONGEST],
    length: u8,
}

impl Word {
    pub const NONE: Self = Self {
        bytes: [0; LONGEST],
        length: 0,
    };

    /// `None` for a text that is too long.
    pub fn new(text: &str) -> Option<Self> {
        let mut word = Self::NONE;
        word.bytes
            .get_mut(..text.len())?
            .copy_from_slice(text.as_bytes());
        word.length = text.len() as u8;
        Some(word)
    }

    pub fn text(&self) -> Option<&str> {
        let text = std::str::from_utf8(&self.bytes[..usize::from(self.length)]).ok()?;
        (!text.is_empty()).then_some(text)
    }
}

impl Serialize for Word {
    fn serialize<S: Serializer>(&self, target: S) -> Result<S::Ok, S::Error> {
        target.serialize_str(self.text().unwrap_or_default())
    }
}

impl<'de> Deserialize<'de> for Word {
    fn deserialize<D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        let text = String::deserialize(source)?;
        Self::new(&text).ok_or_else(|| D::Error::custom("too long"))
    }
}
