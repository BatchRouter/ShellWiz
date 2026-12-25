//! Which drives the tray lists, from what the disk service says.
use crate::pages::disks::shared::{Block, Content, Disks, Kind, Why, protection, size};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stick {
    pub id: String,
    pub name: String,
    pub size: u64,
    /// Free bytes of what is connected.
    pub free: Option<u64>,
    /// Where it is open already.
    pub folder: Option<String>,
    /// A part that can be connected to open it.
    pub connect: Option<String>,
}

impl Stick {
    pub fn detail(&self) -> String {
        match self.free {
            Some(free) => format!("{} free of {}", size(free), size(self.size)),
            None => size(self.size),
        }
    }

    pub fn opens(&self) -> bool {
        self.folder.is_some() || self.connect.is_some()
    }
}

/// USB drives and memory cards. A drive of the system never shows, and none
/// does while it cannot be told which ones those are.
pub fn sticks(disks: &Disks) -> Vec<Stick> {
    if disks.lost {
        return Vec::new();
    }
    let mut found: Vec<Stick> = disks
        .drives
        .iter()
        .filter(|drive| matches!(drive.kind, Kind::Usb | Kind::Card) && drive.size > 0)
        .filter(|drive| protection(disks, &drive.id) != Some(Why::System))
        .map(|drive| {
            let parts: Vec<&Block> = disks.parts(&drive.id).iter().map(|one| one.0).collect();
            let free = parts
                .iter()
                .filter_map(|part| part.used)
                .map(|(used, total)| total.saturating_sub(used))
                .reduce(u64::saturating_add);
            let folder = parts.iter().find_map(|part| part.mounts.first().cloned());
            let connect = parts
                .iter()
                .find(|part| part.can_mount && part.content == Content::Files && !part.hidden)
                .filter(|_| folder.is_none())
                .map(|part| part.name.clone());
            // A card reader says little about the card in it.
            let label = parts.iter().find(|part| !part.label.is_empty());
            let name = match label {
                Some(part) => part.label.clone(),
                None => drive.name.clone(),
            };
            Stick {
                id: drive.id.clone(),
                name,
                size: drive.size,
                free,
                folder,
                connect,
            }
        })
        .collect();
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::disks::shared::Drive;

    fn drive(id: &str, kind: Kind) -> Drive {
        Drive {
            id: id.into(),
            name: format!("Model {id}"),
            size: 32_000_000_000,
            kind,
            ..Default::default()
        }
    }

    fn part(drive: &str, name: &str, mount: Option<&str>) -> Block {
        Block {
            name: name.into(),
            drive: Some(drive.into()),
            content: Content::Files,
            can_mount: true,
            mounts: mount.into_iter().map(str::to_owned).collect(),
            used: mount.map(|_| (10_000_000_000, 31_000_000_000)),
            ..Default::default()
        }
    }

    #[test]
    fn only_drives_that_can_be_pulled_out_and_hold_no_system() {
        let disks = Disks {
            drives: vec![
                drive("inside", Kind::BuiltIn),
                drive("stick", Kind::Usb),
                drive("boot", Kind::Usb),
                drive("card", Kind::Card),
            ],
            blocks: vec![
                part("inside", "sda1", None),
                part("stick", "sdb1", Some("/media/a/B")),
                part("boot", "sdc1", Some("/")),
                part("card", "sdd1", None),
            ],
            lost: false,
        };
        let found = sticks(&disks);
        let ids: Vec<_> = found.iter().map(|stick| &*stick.id).collect();
        assert_eq!(ids, ["card", "stick"]);
        assert_eq!(found[0].connect.as_deref(), Some("sdd1"));
        assert_eq!(found[0].detail(), "32 GB");
        assert_eq!(found[1].folder.as_deref(), Some("/media/a/B"));
        assert_eq!(found[1].connect, None);
        assert_eq!(found[1].detail(), "21 GB free of 32 GB");
        assert!(
            sticks(&Disks {
                lost: true,
                ..disks
            })
            .is_empty()
        );
    }
}
