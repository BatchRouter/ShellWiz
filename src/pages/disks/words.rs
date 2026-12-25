//! What the page says, and what it offers for each part.
use super::protect::Why;
use super::types::{Block, Content, Drive, Health, Kind, What};

pub fn size(bytes: u64) -> String {
    let mut value = bytes as f64;
    let mut unit = 0;
    let units = ["B", "kB", "MB", "GB", "TB", "PB"];
    while value >= 999.95 && unit + 1 < units.len() {
        value /= 1000.;
        unit += 1;
    }
    let text = format!("{value:.1}");
    format!(
        "{} {}",
        text.strip_suffix(".0").unwrap_or(&text),
        units[unit]
    )
}

pub fn drive_line(drive: &Drive) -> String {
    let kind = match drive.kind {
        Kind::BuiltIn => "Built-in drive",
        Kind::Usb => "USB drive",
        Kind::Card => "Memory card",
        Kind::Image => "Disc image",
    };
    format!("{kind} · {}", size(drive.size))
}

pub fn protected_line(why: Why) -> &'static str {
    match why {
        Why::System => {
            "This drive holds the system. It cannot be erased, disconnected or renamed here."
        }
        Why::Spread => {
            "Its files are spread over several drives, so it cannot be erased or renamed here."
        }
        Why::Unsure => {
            "What is on this drive cannot be told, so it cannot be erased, disconnected or renamed here."
        }
    }
}

pub fn part_name(block: &Block) -> String {
    if !block.label.is_empty() {
        return block.label.clone();
    }
    match (block.part, block.layered) {
        (Some(number), _) => format!("Part {number}"),
        (None, true) => "Inside".into(),
        (None, false) => "Whole drive".into(),
    }
}

fn file_system(block: &Block) -> &str {
    match block.content {
        Content::Swap => "swap",
        Content::Locked => "encrypted, locked",
        Content::Open => "encrypted",
        Content::Member => "part of a larger volume",
        _ if block.fs.is_empty() => "nothing on it",
        _ => &block.fs,
    }
}

/// The line under a part's name.
pub fn part_line(block: &Block) -> String {
    let mut line = format!("{} · {}", file_system(block), size(block.size));
    if let Some((used, total)) = block.used {
        line.push_str(&format!(" · {} of {} used", size(used), size(total)));
    }
    if block.swapping {
        line.push_str(" · in use as swap");
    } else if !block.mounts.is_empty() {
        line.push_str(&format!(" · open in {}", block.mounts.join(", ")));
    }
    line
}

/// How full a part is, from 0 to 1.
pub fn filled(used: (u64, u64)) -> f32 {
    match used.1 {
        0 => 0.,
        total => (used.0 as f64 / total as f64).min(1.) as f32,
    }
}

pub fn health_line(health: &Health) -> String {
    let mut line = String::from(if health.failing {
        "Health: failing. Copy what you need to another drive now"
    } else {
        "Health: fine"
    });
    if let Some(celsius) = health.celsius {
        line.push_str(&format!(" · {celsius} °C"));
    }
    if let Some(hours) = health.hours {
        line.push_str(&format!(" · used for {hours} hours"));
    }
    line
}

/// Said while something takes a moment.
pub fn doing(what: &What) -> &'static str {
    match what {
        What::Connect(_) => "Connecting",
        What::Disconnect(_) => "Disconnecting",
        What::Lock(_) => "Locking",
        What::Unlock(..) => "Unlocking",
        What::Rename(..) => "Saving the name. It may ask for your password.",
        What::AtStart(..) => "Saving. It may ask for your password.",
        What::Eject => "Making it ready to take out",
        What::CheckHealth => "Starting the check",
        What::Format(..) => "Erasing. This can take a while.",
    }
}

/// What can be done with a part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Can {
    pub open: bool,
    pub connect: bool,
    pub disconnect: bool,
    pub rename: bool,
    pub unlock: bool,
    pub lock: bool,
    pub at_start: bool,
    pub erase: bool,
}

pub fn can(block: &Block, kind: Kind, protected: Option<Why>) -> Can {
    let free = protected.is_none();
    let may_disconnect = matches!(protected, None | Some(Why::Spread));
    let mounted = !block.mounts.is_empty();
    let files = block.can_mount && block.content == Content::Files;
    Can {
        open: mounted,
        connect: files && !mounted,
        disconnect: files && mounted && may_disconnect,
        // Discs and packed images cannot be written to.
        rename: files && free && !["iso9660", "squashfs"].contains(&&*block.fs),
        unlock: block.content == Content::Locked,
        lock: block.content == Content::Open && may_disconnect,
        at_start: files && may_disconnect && kind != Kind::Image && !block.uuid.is_empty(),
        // Whole drives have their own button, and dividing is not done here.
        erase: free
            && kind != Kind::Image
            && block.part.is_some()
            && block.content != Content::Table,
    }
}

pub fn can_eject(drive: &Drive, protected: Option<Why>) -> bool {
    let movable = drive.kind != Kind::BuiltIn;
    let able = drive.power_off || drive.ejectable || drive.kind == Kind::Image;
    // A locked part is no reason to keep a stick in the computer.
    movable && able && protected != Some(Why::System)
}

/// Whether the whole drive can be erased from here.
pub fn can_erase_drive(drive: &Drive, protected: Option<Why>) -> bool {
    matches!(drive.kind, Kind::Usb | Kind::Card) && protected.is_none()
}

/// The longest name each file system takes.
fn longest(fs: &str) -> usize {
    match fs {
        "vfat" => 11,
        "exfat" => 15,
        "ext2" | "ext3" | "ext4" => 16,
        "xfs" => 12,
        _ => 32,
    }
}

pub fn check_name(fs: &str, name: &str) -> Result<(), String> {
    let longest = longest(fs);
    // vfat counts bytes of an old code page, so letters beyond ASCII may take more.
    let length = if fs.starts_with("ext") || fs == "xfs" {
        name.len()
    } else {
        name.chars().count()
    };
    if length > longest {
        Err(format!("The name can have at most {longest} letters here."))
    } else if name.chars().any(|c| c.is_control() || c == '/') {
        Err("The name cannot have a slash in it.".into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
