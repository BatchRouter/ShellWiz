//! The name of a time zone, small enough to be an option.
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

const LONGEST: usize = 40;

/// Such as `Asia/Tokyo`, or none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Zone {
    bytes: [u8; LONGEST],
    length: u8,
}

impl Zone {
    pub const NONE: Self = Self {
        bytes: [0; LONGEST],
        length: 0,
    };

    /// `None` for a name that is longer than any zone has.
    pub fn named(name: &str) -> Option<Self> {
        let mut zone = Self::NONE;
        zone.bytes
            .get_mut(..name.len())?
            .copy_from_slice(name.as_bytes());
        zone.length = name.len() as u8;
        Some(zone)
    }

    pub fn name(&self) -> Option<&str> {
        let name = std::str::from_utf8(&self.bytes[..usize::from(self.length)]).ok()?;
        (!name.is_empty()).then_some(name)
    }

    /// `America/Buenos_Aires` as `Buenos Aires`.
    pub fn city(&self) -> Option<String> {
        let name = self.name()?;
        Some(name.rsplit('/').next()?.replace('_', " "))
    }
}

impl Serialize for Zone {
    fn serialize<S: Serializer>(&self, target: S) -> Result<S::Ok, S::Error> {
        target.serialize_str(self.name().unwrap_or_default())
    }
}

impl<'de> Deserialize<'de> for Zone {
    fn deserialize<D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        let name = String::deserialize(source)?;
        Self::named(&name).ok_or_else(|| D::Error::custom("not a time zone"))
    }
}
