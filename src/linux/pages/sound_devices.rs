//! Which speakers and microphone are used, through `pactl`.
use crate::{control, sound};
use std::path::PathBuf;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(3);
/// The server's value for 100%.
const FULL: u64 = 0x10000;
/// The most the desktop allows when louder than 100% is turned on.
pub const LOUDEST: u32 = 150;
const SCHEMA: &str = "org.cinnamon.desktop.sound";
const AMPLIFY: &str = "allow-amplified-volume";
const FAILED: &str = "The sound system did not make the change.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Microphone {
    /// What moves recording apps along to another microphone.
    index: u64,
    pub device: Device,
    pub level: u8,
    pub muted: bool,
}

/// A sound card and the ways it can be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub device: Device,
    pub profiles: Vec<Device>,
    pub active: String,
}

/// The chosen speakers, channel by channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub channels: Vec<String>,
    volumes: Vec<u64>,
}

impl Output {
    /// From -100, all left, to 100, all right. `None` without two sides.
    pub fn balance(&self) -> Option<i32> {
        balance(&self.channels, &self.volumes)
    }

    pub fn percent(&self) -> u32 {
        let loudest = self.volumes.iter().copied().max().unwrap_or(0);
        ((loudest * 100 + FULL / 2) / FULL).min(u32::MAX.into()) as u32
    }
}

/// The rarely used choices, read only while they are shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct More {
    pub output: Option<Output>,
    pub cards: Vec<Card>,
    /// Whether louder than 100% is allowed, where the desktop has the setting.
    pub amplify: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub speakers: Vec<Device>,
    pub speaker: String,
    pub microphones: Vec<Microphone>,
    pub microphone: String,
    pub more: Option<More>,
}

impl State {
    pub fn microphone(&self) -> Option<&Microphone> {
        self.microphones
            .iter()
            .find(|mic| mic.device.name == self.microphone)
    }
}

fn pactl(arguments: &[&str]) -> Result<String, String> {
    control::run("pactl", arguments, LIMIT)
}

fn one_line(arguments: &[&str]) -> Result<String, String> {
    pactl(arguments).map(|text| text.trim().to_owned())
}

/// `None` when there is no sound to choose. The mixer below says why.
pub fn read(more: bool) -> Option<State> {
    let speakers = sound::read()
        .ok()?
        .sinks
        .iter()
        .map(|sink| Device {
            name: sink.name.clone(),
            label: sink.label.clone(),
        })
        .collect();
    // Asked each time, so a change shows at once.
    let speaker = one_line(&["get-default-sink"]).ok()?;
    let more = more.then(|| read_more(&speaker));
    Some(State {
        speakers,
        speaker,
        more,
        microphones: microphones(&pactl(&["list", "sources"]).ok()?),
        microphone: one_line(&["get-default-source"]).unwrap_or_default(),
    })
}

fn read_more(speaker: &str) -> More {
    More {
        output: output(speaker).ok(),
        cards: pactl(&["list", "cards"])
            .map(|list| cards(&list))
            .unwrap_or_default(),
        amplify: control::has_key(SCHEMA, AMPLIFY)
            .then(|| control::get(SCHEMA, AMPLIFY).is_ok_and(|value| value == "true")),
    }
}

fn output(name: &str) -> Result<Output, String> {
    let list = pactl(&["list", "sinks"])?;
    find_output(&list, name).ok_or_else(|| FAILED.to_owned())
}

/// The value of a field indented by one tab.
fn field<'a>(block: &'a str, name: &str) -> Option<&'a str> {
    block.lines().find_map(|line| {
        let value = line.strip_prefix('\t')?.strip_prefix(name)?;
        Some(value.strip_prefix(": ")?.trim())
    })
}

fn find_output(list: &str, name: &str) -> Option<Output> {
    let block = list
        .split("Sink #")
        .skip(1)
        .find(|block| field(block, "Name") == Some(name))?;
    let channels: Vec<_> = field(block, "Channel Map")?
        .split(',')
        .map(str::to_owned)
        .collect();
    let volumes = volumes(field(block, "Volume")?);
    (volumes.len() == channels.len()).then_some(Output { channels, volumes })
}

/// Each channel of `front-left: 65536 / 100% / 0.00 dB, ...`.
fn volumes(text: &str) -> Vec<u64> {
    text.split(',')
        .filter_map(|channel| {
            let value = channel.split('/').next()?.rsplit(':').next()?;
            value.trim().parse().ok()
        })
        .collect()
}

/// The loudest channel on the side that `word` names.
fn side(channels: &[String], volumes: &[u64], word: &str) -> Option<u64> {
    channels
        .iter()
        .zip(volumes)
        .filter(|(channel, _)| channel.contains(word))
        .map(|(_, volume)| *volume)
        .max()
}

fn balance(channels: &[String], volumes: &[u64]) -> Option<i32> {
    let left = side(channels, volumes, "left")?;
    let right = side(channels, volumes, "right")?;
    let loud = left.max(right);
    if loud == 0 {
        return Some(0);
    }
    let lean = ((loud - left.min(right)) * 100 + loud / 2) / loud;
    Some(if right >= left {
        lean as i32
    } else {
        -(lean as i32)
    })
}

/// New volumes where one side is quieter by `balance`. Centre and bass stay.
fn balanced(channels: &[String], volumes: &[u64], balance: i32) -> Vec<u64> {
    let left = side(channels, volumes, "left").unwrap_or(0);
    let right = side(channels, volumes, "right").unwrap_or(0);
    let loud = left.max(right);
    let quiet = loud * (100 - balance.unsigned_abs().min(100) as u64) / 100;
    let (new_left, new_right) = if balance > 0 {
        (quiet, loud)
    } else {
        (loud, quiet)
    };
    channels
        .iter()
        .zip(volumes)
        .map(|(channel, &volume)| {
            let (old, new) = if channel.contains("left") {
                (left, new_left)
            } else if channel.contains("right") {
                (right, new_right)
            } else {
                return volume;
            };
            (volume * new + old / 2).checked_div(old).unwrap_or(new)
        })
        .collect()
}

/// Cards with their profiles, leaving out the ones that cannot be used now.
fn cards(list: &str) -> Vec<Card> {
    list.split("Card #").skip(1).filter_map(card).collect()
}

fn card(block: &str) -> Option<Card> {
    let name = field(block, "Name")?;
    let label = block
        .lines()
        .find_map(|line| line.trim().strip_prefix("device.description = "))
        .map_or(name, |label| label.trim_matches('"'));
    let active = field(block, "Active Profile")?.to_owned();
    let profiles = block
        .lines()
        .skip_while(|line| *line != "\tProfiles:")
        .skip(1)
        .take_while(|line| line.starts_with("\t\t"))
        .filter_map(|line| {
            // `name: Label (sinks: 1, ..., available: yes)`; names have colons.
            let (name, rest) = line.trim().split_once(": ")?;
            let (label, about) = rest.rsplit_once(" (")?;
            (name == active || !about.contains("available: no")).then(|| Device {
                name: name.to_owned(),
                label: label.to_owned(),
            })
        })
        .collect();
    Some(Card {
        device: Device {
            name: name.to_owned(),
            label: label.to_owned(),
        },
        profiles,
        active,
    })
}

pub fn set_profile(card: &str, profile: &str) -> Result<(), String> {
    run("set-card-profile", card, &[profile])
}

pub fn set_balance(name: &str, balance: i32) -> Result<(), String> {
    let now = output(name)?;
    let new: Vec<_> = balanced(&now.channels, &now.volumes, balance)
        .iter()
        .map(u64::to_string)
        .collect();
    let new: Vec<_> = new.iter().map(String::as_str).collect();
    run("set-sink-volume", name, &new)
}

/// Keeps the balance: `pactl` scales every channel from the loudest one.
pub fn set_output_level(name: &str, percent: u32) -> Result<(), String> {
    let now = output(name)?;
    let target = u64::from(percent.min(LOUDEST)) * FULL / 100;
    let loudest = now.volumes.iter().copied().max().unwrap_or(0);
    let new: Vec<_> = now
        .volumes
        .iter()
        .map(|&volume| {
            (volume * target + loudest / 2)
                .checked_div(loudest)
                .unwrap_or(target)
                .to_string()
        })
        .collect();
    let new: Vec<_> = new.iter().map(String::as_str).collect();
    run("set-sink-volume", name, &new)
}

pub fn set_amplify(on: bool, speaker: &str) -> Result<(), String> {
    control::set(SCHEMA, AMPLIFY, if on { "true" } else { "false" })
        .map_err(|_| FAILED.to_owned())?;
    crate::sound::boost(on);
    // Nobody expects it to stay louder than the limit they just chose.
    if !on && output(speaker)?.percent() > 100 {
        set_output_level(speaker, 100)?;
    }
    Ok(())
}

/// The installed spoken sample for a channel, and what to call the channel.
pub fn test_sound(channel: &str) -> Option<(&'static str, PathBuf)> {
    let (title, file) = match channel {
        "mono" => ("Speaker", "Front_Center"),
        "front-left" => ("Left", "Front_Left"),
        "front-right" => ("Right", "Front_Right"),
        "front-center" => ("Center", "Front_Center"),
        "rear-left" => ("Rear left", "Rear_Left"),
        "rear-right" => ("Rear right", "Rear_Right"),
        "rear-center" => ("Rear center", "Rear_Center"),
        "side-left" => ("Side left", "Side_Left"),
        "side-right" => ("Side right", "Side_Right"),
        "lfe" => ("Bass", "Noise"),
        _ => return None,
    };
    let path = PathBuf::from(format!("/usr/share/sounds/alsa/{file}.wav"));
    path.is_file().then_some((title, path))
}

pub fn play_test(speaker: &str, channel: &str) -> Result<(), String> {
    let (_, file) = test_sound(channel).ok_or("There is no test sound for this speaker.")?;
    let device = format!("--device={speaker}");
    let map = format!("--channel-map={channel}");
    let file = file.to_string_lossy();
    control::run("paplay", &[&device, &map, "--no-remix", &file], LIMIT)
        .map(drop)
        .map_err(|_| "The test sound could not be played.".into())
}

/// Sources that are not just a copy of what an output plays.
fn microphones(list: &str) -> Vec<Microphone> {
    list.split("Source #")
        .skip(1)
        .filter_map(microphone)
        .collect()
}

/// One block: the index, then fields indented by one tab.
fn microphone(block: &str) -> Option<Microphone> {
    if field(block, "Monitor of Sink").is_some_and(|sink| sink != "n/a") {
        return None;
    }
    let name = field(block, "Name")?;
    let label = field(block, "Description").filter(|label| *label != "(null)");
    Some(Microphone {
        index: block.lines().next()?.trim().parse().ok()?,
        device: Device {
            name: name.to_owned(),
            label: label.unwrap_or(name).to_owned(),
        },
        level: level(field(block, "Volume")?)?,
        muted: field(block, "Mute") == Some("yes"),
    })
}

/// The loudest channel of `front-left: 65536 / 100% / 0.00 dB, ...`.
fn level(volume: &str) -> Option<u8> {
    let loudest = volumes(volume).into_iter().max()?;
    Some(((loudest * 100 + FULL / 2) / FULL).min(100) as u8)
}

/// Names come from the sound server, but must never look like an option.
fn run(command: &str, name: &str, more: &[&str]) -> Result<(), String> {
    if name.starts_with('-') {
        return Err(FAILED.into());
    }
    let arguments: Vec<_> = [command, name]
        .into_iter()
        .chain(more.iter().copied())
        .collect();
    pactl(&arguments).map(drop).map_err(|_| FAILED.into())
}

/// Streams of `pactl list short`, as `id <tab> device index <tab> ...`, that
/// are on the device with this index.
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

/// The index of a device in `pactl list short sinks`.
fn index_of(list: &str, name: &str) -> Option<u64> {
    list.lines().find_map(|line| {
        let mut columns = line.split('\t');
        let index = columns.next()?.parse().ok()?;
        (columns.next()? == name).then_some(index)
    })
}

/// Moves what plays now along. An app that cannot move stays where it is.
fn move_streams(kind: &str, from: u64, to: &str) {
    if let Ok(list) = pactl(&["list", "short", kind]) {
        let command = match kind {
            "sink-inputs" => "move-sink-input",
            _ => "move-source-output",
        };
        for stream in streams_on(&list, from) {
            let _ = pactl(&[command, stream, to]);
        }
    }
}

pub fn set_speakers(name: &str) -> Result<(), String> {
    let old = one_line(&["get-default-sink"]).unwrap_or_default();
    let old = pactl(&["list", "short", "sinks"])
        .ok()
        .and_then(|list| index_of(&list, &old));
    run("set-default-sink", name, &[])?;
    if let Some(old) = old {
        move_streams("sink-inputs", old, name);
    }
    Ok(())
}

/// Recording apps follow only from the old microphone. One that records what
/// the speakers play stays where it is.
pub fn set_microphone(name: &str, old: Option<&Microphone>) -> Result<(), String> {
    run("set-default-source", name, &[])?;
    if let Some(old) = old {
        move_streams("source-outputs", old.index, name);
    }
    Ok(())
}

pub fn set_level(name: &str, percent: u8) -> Result<(), String> {
    run(
        "set-source-volume",
        name,
        &[&format!("{}%", percent.min(100))],
    )
}

pub fn set_mute(name: &str, muted: bool) -> Result<(), String> {
    run("set-source-mute", name, &[if muted { "1" } else { "0" }])
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCES: &str = "Source #5
\tName: out.monitor
\tDescription: Monitor of Speakers
\tMute: no
\tVolume: mono: 65536 / 100% / 0.00 dB
\tMonitor of Sink: out
Source #6
\tName: mic
\tDescription: Desk microphone
\tMute: yes
\tVolume: front-left: 32768 /  50% / -18.06 dB,   front-right: 45875 /  70% / -9.29 dB
\t        balance 0.00
\tBase Volume: 65536 / 100% / 0.00 dB
\tMonitor of Sink: n/a
\tProperties:
\t\tdevice.class = \"sound\"
";

    #[test]
    fn microphones_leave_out_copies_of_outputs() {
        let found = microphones(SOURCES);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].index, 6);
        assert_eq!(found[0].device.label, "Desk microphone");
        assert_eq!((found[0].level, found[0].muted), (70, true));
        assert!(microphones("").is_empty());
    }

    #[test]
    fn balance_is_read_and_set_by_side() {
        let list = "Sink #1\n\tName: out\n\tChannel Map: front-left,front-right,lfe\n\
                    \tVolume: front-left: 32768 / 50% / 0 dB,   front-right: 65536 / 100% / 0 dB,   lfe: 100 / 0% / 0 dB\n";
        let output = find_output(list, "out").unwrap();
        assert_eq!((output.balance(), output.percent()), (Some(50), 100));
        assert_eq!(find_output(list, "gone"), None);
        let set = |b| balanced(&output.channels, &output.volumes, b);
        assert_eq!(set(0), [65536, 65536, 100]);
        assert_eq!(set(-25), [65536, 49152, 100]);
        assert_eq!(set(100), [0, 65536, 100]);
        let mono = ["mono".to_owned()];
        assert_eq!(balance(&mono, &[5]), None);
    }

    #[test]
    fn profiles_that_cannot_be_used_are_left_out() {
        let found = cards(
            "Card #0\n\tName: card\n\tProperties:\n\t\tdevice.description = \"Built-in\"\n\
             \tProfiles:\n\t\toff: Off (sinks: 0, available: yes)\n\
             \t\toutput:a+input:b: Duplex (sinks: 1, available: yes)\n\
             \t\toutput:hdmi: Digital (HDMI) Output (sinks: 1, available: no)\n\
             \tActive Profile: output:a+input:b\n\tPorts:\n\t\tx: X (type: y, available: no)\n",
        );
        assert_eq!(found[0].device.label, "Built-in");
        let names: Vec<_> = found[0].profiles.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["off", "output:a+input:b"]);
        assert_eq!(found[0].active, "output:a+input:b");
    }

    #[test]
    fn only_streams_of_the_old_device_move() {
        let sinks = "3\tout\tdriver\tspec\tIDLE\n8\theadset\tdriver\tspec\tRUNNING\n";
        assert_eq!(index_of(sinks, "headset"), Some(8));
        assert_eq!(index_of(sinks, "gone"), None);
        let streams = "40\t3\t12\tdriver\tspec\n41\t8\t13\tdriver\tspec\n42\t3\t-\tx\ty\n";
        assert_eq!(streams_on(streams, 3), ["40", "42"]);
        assert!(streams_on("garbage", 3).is_empty());
    }
}
