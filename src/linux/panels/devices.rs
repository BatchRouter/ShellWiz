//! Default speaker and microphone through pactl. What plays or records now
//! moves along.
use super::{Devices, List, Side};
use crate::control;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(5);

fn pactl(arguments: &[&str]) -> Result<String, ()> {
    control::run("pactl", arguments, LIMIT).map_err(drop)
}

struct Source {
    index: u64,
    name: String,
    label: String,
}

/// The value of a field indented by one tab.
fn field<'a>(block: &'a str, name: &str) -> Option<&'a str> {
    block.lines().find_map(|line| {
        let value = line.strip_prefix('\t')?.strip_prefix(name)?;
        Some(value.strip_prefix(": ")?.trim())
    })
}

/// The blocks of `pactl list`, without the sources that only copy what a
/// speaker plays.
fn listed(list: &str, kind: &str) -> Vec<Source> {
    list.split(kind)
        .skip(1)
        .filter(|block| field(block, "Monitor of Sink").is_none_or(|sink| sink == "n/a"))
        .filter_map(|block| {
            let name = field(block, "Name")?;
            let label = field(block, "Description").filter(|label| *label != "(null)");
            Some(Source {
                index: block.lines().next()?.trim().parse().ok()?,
                name: name.to_owned(),
                label: label.unwrap_or(name).to_owned(),
            })
        })
        .collect()
}

fn side(side: Side) -> Result<(Vec<Source>, String), ()> {
    let (list, kind, default) = match side {
        Side::Speaker => ("sinks", "Sink #", "get-default-sink"),
        Side::Microphone => ("sources", "Source #", "get-default-source"),
    };
    let found = listed(&pactl(&["list", list])?, kind);
    Ok((found, pactl(&[default])?.trim().to_owned()))
}

pub fn read() -> Devices {
    let list = |which| {
        let (found, current) = side(which).unwrap_or_default();
        List {
            devices: found.into_iter().map(|d| (d.name, d.label)).collect(),
            current,
        }
    };
    Devices {
        lists: [list(Side::Speaker), list(Side::Microphone)],
    }
}

/// The streams of `pactl list short` that are on the device with this index.
fn streams_on(list: &str, device: u64) -> Vec<&str> {
    list.lines()
        .filter_map(|line| {
            let mut columns = line.split('\t');
            let id = columns.next()?;
            let on: u64 = columns.next()?.parse().ok()?;
            (on == device && id.bytes().all(|byte| byte.is_ascii_digit())).then_some(id)
        })
        .collect()
}

pub fn set(which: Side, name: &str) -> Result<(), ()> {
    // Names come from the sound server, but must never look like an option.
    if name.starts_with('-') {
        return Err(());
    }
    let (found, current) = side(which)?;
    let old = found.iter().find(|d| d.name == current).map(|d| d.index);
    let (default, streams, moves) = match which {
        Side::Speaker => ("set-default-sink", "sink-inputs", "move-sink-input"),
        Side::Microphone => ("set-default-source", "source-outputs", "move-source-output"),
    };
    pactl(&[default, name])?;
    // Only from the old device, so an app that records what the speakers play
    // stays where it is. One that cannot move stays too.
    if let Some(old) = old
        && let Ok(list) = pactl(&["list", "short", streams])
    {
        for stream in streams_on(&list, old) {
            let _ = pactl(&[moves, stream, name]);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_of_speakers_are_not_microphones() {
        let list = "Source #5\n\tName: out.monitor\n\tMonitor of Sink: out\n\
                    Source #6\n\tName: mic\n\tDescription: Desk microphone\n\tMonitor of Sink: n/a\n";
        let found = listed(list, "Source #");
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].index, found[0].label.as_str()),
            (6, "Desk microphone")
        );
    }

    #[test]
    fn only_streams_of_the_old_device_move() {
        let list = "40\t1\t9\tx\n41\t2\t9\tx\n-x\t1\t9\tx\n";
        assert_eq!(streams_on(list, 1), ["40"]);
    }
}
