//! PipeWire and PulseAudio through pactl, shared by the taskbar and the mixer.
//!
//! One `pactl subscribe` child reports changes, so the sound server is only
//! read again after something changed. Callers are worker threads: every call
//! here may wait for a child process.
//!
//! The plain listing is read on purpose: the JSON one of pactl 16 turns every
//! name with a non-ASCII letter into "(null)", and pactl 15 has none.
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, Once};
use std::time::{Duration, Instant};

/// The server's value for 100%.
const FULL: u64 = 0x10000;
/// The most that can be chosen where the desktop allows more than 100%.
const BOOSTED: u8 = 150;
const SETTINGS: (&str, &str) = ("org.cinnamon.desktop.sound", "allow-amplified-volume");
const TIME_LIMIT: Duration = Duration::from_secs(3);
/// How old a reading may get when there is nothing to report changes.
const UNWATCHED_AGE: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Problem {
    NoPactl = 1,
    OldPactl,
    NoServer,
}

impl Problem {
    fn text(self) -> &'static str {
        match self {
            Self::NoPactl => "Sound needs the pactl program (package pulseaudio-utils).",
            Self::OldPactl => "Sound needs pactl 15 or newer.",
            Self::NoServer => "The sound server is not responding.",
        }
    }
}

/// One value per channel, in the order pactl takes them back.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Volume {
    channels: Vec<u32>,
    pub(crate) muted: bool,
}

impl Volume {
    fn loudest(&self) -> u64 {
        self.channels.iter().copied().max().unwrap_or(0).into()
    }

    pub(crate) fn percent(&self) -> u8 {
        ((self.loudest() * 100 + FULL / 2) / FULL).min(BOOSTED.into()) as u8
    }

    /// Scales every channel so the loudest reaches `percent`, keeping balance.
    fn scaled(&self, percent: u8) -> Vec<String> {
        let target = (u64::from(percent.min(BOOSTED)) * FULL + 50) / 100;
        let loudest = self.loudest();
        self.channels
            .iter()
            .map(|&channel| {
                (u64::from(channel) * target + loudest / 2)
                    .checked_div(loudest)
                    .unwrap_or(target)
                    .to_string()
            })
            .collect()
    }
}

#[derive(Debug)]
pub(crate) struct Sink {
    index: u64,
    /// Stable across restarts, unlike the index.
    pub(crate) name: String,
    pub(crate) label: String,
    pub(crate) volume: Volume,
}

#[derive(Debug)]
pub(crate) struct Stream {
    pub(crate) index: u64,
    sink: u64,
    pub(crate) name: String,
    pub(crate) volume: Volume,
}

pub(crate) struct State {
    default: Option<String>,
    pub(crate) sinks: Vec<Sink>,
    /// `None` when the server's app list could not be read.
    streams: Option<Vec<Stream>>,
}

impl State {
    pub(crate) fn default_sink(&self) -> Option<&Sink> {
        self.sink(self.default.as_deref()?)
    }

    pub(crate) fn sink(&self, name: &str) -> Option<&Sink> {
        self.sinks.iter().find(|sink| sink.name == name)
    }

    pub(crate) fn streams_on<'a>(
        &'a self,
        sink: &Sink,
    ) -> Option<impl Iterator<Item = &'a Stream> + use<'a>> {
        let index = sink.index;
        Some(
            self.streams
                .as_ref()?
                .iter()
                .filter(move |s| s.sink == index),
        )
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Control<'a> {
    Output(&'a str),
    App(u64),
}

struct Reading {
    state: Result<Arc<State>, Problem>,
    generation: u64,
    at: Instant,
}

static LIMIT: AtomicU8 = AtomicU8::new(100);
static CHANGES: AtomicU64 = AtomicU64::new(0);
static WATCHING: AtomicBool = AtomicBool::new(false);
static PROBLEM: AtomicU8 = AtomicU8::new(0);
static READING: Mutex<Option<Reading>> = Mutex::new(None);

/// Why sound is unavailable, for the screen. Never waits.
pub(crate) fn problem() -> Option<&'static str> {
    [Problem::NoPactl, Problem::OldPactl, Problem::NoServer]
        .into_iter()
        .find(|&problem| problem as u8 == PROBLEM.load(Ordering::Relaxed))
        .map(Problem::text)
}

/// How far the volume can be turned up. Never waits.
pub(crate) fn limit() -> u8 {
    LIMIT.load(Ordering::Relaxed)
}

/// Follows the choice to allow more than 100%.
pub(crate) fn boost(allowed: bool) {
    LIMIT.store(if allowed { BOOSTED } else { 100 }, Ordering::Relaxed);
}

pub(crate) fn read() -> Result<Arc<State>, Problem> {
    static WATCHER: Once = Once::new();
    WATCHER.call_once(|| {
        let (schema, key) = SETTINGS;
        boost(crate::control::get(schema, key).is_ok_and(|value| value == "true"));
        let _ = std::thread::Builder::new()
            .name("shellwiz-sound-events".into())
            .spawn(watch);
    });
    let mut reading = READING.lock().unwrap();
    let generation = CHANGES.load(Ordering::SeqCst);
    if let Some(last) = reading.as_ref()
        && last.generation == generation
        && (last.state.is_ok() && WATCHING.load(Ordering::SeqCst)
            || last.at.elapsed() < UNWATCHED_AGE)
    {
        return last.state.clone();
    }
    let state = read_server().map(Arc::new);
    let problem = state.as_ref().err().map_or(0, |&problem| problem as u8);
    PROBLEM.store(problem, Ordering::Relaxed);
    *reading = Some(Reading {
        state: state.clone(),
        generation,
        at: Instant::now(),
    });
    state
}

/// Writes only what is given; volume and mute never disturb each other.
pub(crate) fn change(
    control: Control,
    current: &Volume,
    volume: Option<u8>,
    muted: Option<bool>,
) -> bool {
    let (kind, id) = match control {
        Control::Output(name) => ("sink", name.to_owned()),
        Control::App(index) => ("sink-input", index.to_string()),
    };
    let mut succeeded = true;
    if let Some(percent) = volume {
        let mut arguments = vec![format!("set-{kind}-volume"), id.clone()];
        arguments.extend(current.scaled(percent));
        succeeded &= run(pactl().args(arguments)).is_ok();
    }
    if let Some(muted) = muted {
        let flag = if muted { "1" } else { "0" };
        succeeded &= run(pactl().args([&format!("set-{kind}-mute"), &id, flag])).is_ok();
    }
    CHANGES.fetch_add(1, Ordering::SeqCst);
    succeeded
}

/// C.UTF-8 keeps labels and numbers untranslated and names intact.
fn pactl() -> Command {
    let mut command = Command::new("pactl");
    command.env("LC_ALL", "C.UTF-8").stdin(Stdio::null());
    command
}

fn run(command: &mut Command) -> Result<String, Problem> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => Problem::NoPactl,
            _ => Problem::NoServer,
        })?;
    // Read on another thread so a stuck server cannot hold the caller.
    let (Some(mut stdout), Some(mut stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(stop(child));
    };
    let (send, receive) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let (mut out, mut error) = (Vec::new(), Vec::new());
        let complete = stdout.read_to_end(&mut out).is_ok();
        let _ = stderr.read_to_end(&mut error);
        let _ = send.send((complete, out, error));
    });
    let Ok((true, out, error)) = receive.recv_timeout(TIME_LIMIT) else {
        return Err(stop(child));
    };
    match child.wait() {
        Ok(status) if status.success() => Ok(String::from_utf8_lossy(&out).into_owned()),
        _ => Err(failure(&String::from_utf8_lossy(&error))),
    }
}

fn stop(mut child: Child) -> Problem {
    let _ = child.kill();
    let _ = child.wait();
    Problem::NoServer
}

fn failure(stderr: &str) -> Problem {
    if stderr.contains("No valid command") {
        Problem::OldPactl
    } else {
        Problem::NoServer
    }
}

fn read_server() -> Result<State, Problem> {
    let sinks = parse_sinks(&run(pactl().args(["list", "sinks"]))?);
    let default = run(pactl().arg("get-default-sink"))?;
    let streams = run(pactl().args(["list", "sink-inputs"]))
        .ok()
        .map(|list| parse_streams(&list, std::process::id()));
    Ok(State {
        default: Some(default.trim().to_owned()),
        sinks,
        streams,
    })
}

/// One output or stream of `pactl list`.
#[derive(Default)]
struct Entry<'a> {
    index: u64,
    fields: HashMap<&'a str, &'a str>,
    properties: HashMap<&'a str, String>,
}

impl Entry<'_> {
    fn field(&self, key: &str) -> Option<&str> {
        named(self.fields.get(key).copied())
    }

    fn property(&self, key: &str) -> Option<&str> {
        named(self.properties.get(key).map(String::as_str))
    }

    /// `None` for an entry without a volume to control.
    fn volume(&self) -> Option<Volume> {
        // "front-left: 65536 / 100% / 0.00 dB,   front-right: ..."
        let channels: Vec<u32> = self
            .field("Volume")?
            .split(',')
            .filter_map(|channel| {
                let value = channel.split('/').next()?.rsplit(':').next()?;
                value.trim().parse().ok()
            })
            .collect();
        (!channels.is_empty()).then(|| Volume {
            channels,
            muted: self.field("Mute") == Some("yes"),
        })
    }
}

fn named(text: Option<&str>) -> Option<&str> {
    text.map(str::trim)
        .filter(|text| !text.is_empty() && *text != "(null)")
}

/// Blocks start with `heading` and the index; fields are indented by one tab
/// and properties (`key = "value"`) by two.
fn entries<'a>(list: &'a str, heading: &str) -> Vec<Entry<'a>> {
    let mut entries: Vec<Entry> = Vec::new();
    for line in list.lines() {
        if let Some(index) = line.strip_prefix(heading) {
            if let Ok(index) = index.trim().parse() {
                entries.push(Entry {
                    index,
                    ..Entry::default()
                });
            }
        } else if let Some(entry) = entries.last_mut() {
            if let Some(property) = line.strip_prefix("\t\t") {
                if let Some((key, value)) = property.split_once(" = ") {
                    let value = value.strip_prefix('"').unwrap_or(value);
                    let value = value.strip_suffix('"').unwrap_or(value);
                    entry.properties.insert(key, value.replace("\\\"", "\""));
                }
            } else if let Some((key, value)) = line
                .strip_prefix('\t')
                .and_then(|field| field.split_once(": "))
            {
                entry.fields.insert(key, value);
            }
        }
    }
    entries
}

fn parse_sinks(list: &str) -> Vec<Sink> {
    entries(list, "Sink #")
        .iter()
        .filter_map(|entry| {
            let name = entry.field("Name")?;
            Some(Sink {
                index: entry.index,
                name: name.to_owned(),
                label: entry.field("Description").unwrap_or(name).to_owned(),
                volume: entry.volume()?,
            })
        })
        .collect()
}

/// Playback streams, without ShellWiz's own and level meters.
fn parse_streams(list: &str, own_process: u32) -> Vec<Stream> {
    let own_process = own_process.to_string();
    entries(list, "Sink Input #")
        .iter()
        .filter_map(|entry| {
            let binary = entry.property("application.process.binary");
            if entry.property("application.process.id") == Some(&own_process)
                || binary.is_some_and(|binary| binary.starts_with("shellwiz"))
                || entry.property("media.name") == Some("Peak detect")
            {
                return None;
            }
            let name = if entry.property("media.role") == Some("event") {
                "System sounds"
            } else {
                entry
                    .property("application.name")
                    .or_else(|| entry.property("media.name"))
                    .or(binary)
                    .unwrap_or("Unknown app")
            };
            Some(Stream {
                index: entry.index,
                sink: entry.field("Sink")?.parse().ok()?,
                name: name.to_owned(),
                volume: entry.volume()?,
            })
        })
        .collect()
}

/// Clients come and go with every pactl call, ours included, so only outputs,
/// streams and the default output count as changes.
fn is_change(event: &str) -> bool {
    [" on sink #", " on sink-input #", " on server"]
        .iter()
        .any(|part| event.contains(part))
}

fn subscribe() -> std::io::Result<Child> {
    let mut command = pactl();
    command
        .arg("subscribe")
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let parent = std::process::id();
    // SAFETY: prctl and getppid are async-signal-safe. The signal follows the
    // spawning thread, which is the watcher that lives as long as the app.
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0
                || libc::getppid() as u32 != parent
            {
                return Err(std::io::Error::other("ShellWiz is gone"));
            }
            Ok(())
        });
    }
    command.spawn()
}

/// Keeps one subscription running, also after the sound server restarts.
fn watch() {
    let mut pause = Duration::from_secs(1);
    loop {
        let started = Instant::now();
        if let Ok(mut child) = subscribe() {
            // pactl says nothing once connected. Give it a moment, then read
            // again to cover what changed before it was listening.
            std::thread::sleep(Duration::from_millis(300));
            if matches!(child.try_wait(), Ok(None))
                && let Some(events) = child.stdout.take()
            {
                WATCHING.store(true, Ordering::SeqCst);
                CHANGES.fetch_add(1, Ordering::SeqCst);
                for event in BufReader::new(events).lines().map_while(Result::ok) {
                    if is_change(&event) {
                        CHANGES.fetch_add(1, Ordering::SeqCst);
                    }
                }
                WATCHING.store(false, Ordering::SeqCst);
                CHANGES.fetch_add(1, Ordering::SeqCst);
            }
            stop(child);
        }
        if started.elapsed() > Duration::from_secs(30) {
            pause = Duration::from_secs(1);
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_secs(10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SINKS: &str = "Sink #4
\tState: RUNNING
\tName: speakers
\tDescription: Kõlarid
\tMute: no
\tVolume: front-left: 91750 / 140% / 8.77 dB,   front-right: 45875 /  70% / -9.29 dB
\t        balance -0.50
\tBase Volume: 65536 / 100% / 0.00 dB
\tProperties:
\t\tdevice.description = \"Kõlarid\"
\tPorts:
\t\tanalog-output: Speakers (type: Speaker)
Sink #7
\tName: mono
\tDescription: (null)
\tMute: yes
\tVolume: mono: 32768 /  50% / -18.06 dB
Sink #9
\tName: silent
\tMute: no
";

    #[test]
    fn outputs_keep_channel_order_and_fall_back_to_their_name() {
        let sinks = parse_sinks(SINKS);
        assert_eq!(sinks.len(), 2, "an output without a volume is skipped");
        assert_eq!((sinks[0].index, sinks[0].label.as_str()), (4, "Kõlarid"));
        assert_eq!(sinks[0].volume.channels, [91750, 45875]);
        assert_eq!(sinks[0].volume.percent(), 140);
        assert!(!sinks[0].volume.muted);
        assert_eq!(sinks[1].label, "mono");
        assert_eq!(sinks[1].volume.percent(), 50);
        assert!(sinks[1].volume.muted);
        assert!(parse_sinks("").is_empty());
    }

    #[test]
    fn volume_scaling_keeps_balance_and_reads_back_the_same() {
        let volume = |channels: &[u32]| Volume {
            channels: channels.to_vec(),
            muted: false,
        };
        assert_eq!(volume(&[60000, 30000]).scaled(50), ["32768", "16384"]);
        assert_eq!(volume(&[0, 0]).scaled(100), ["65536", "65536"]);
        for percent in 0..=BOOSTED {
            let written = volume(&[40000]).scaled(percent)[0].parse().unwrap();
            assert_eq!(volume(&[written]).percent(), percent);
        }
    }

    #[test]
    fn streams_hide_meters_and_shellwiz_and_keep_paused_apps() {
        let stream = |index: u32, properties: &[&str]| {
            let mut block = format!(
                "Sink Input #{index}\n\tSink: 4\n\tCorked: yes\n\tMute: no\n\
                 \tVolume: mono: 65536 / 100% / 0.00 dB\n\tProperties:\n"
            );
            for property in properties {
                block.push_str(&format!("\t\t{property}\n"));
            }
            block
        };
        let list = [
            stream(
                1,
                &[
                    r#"application.name = "The \"Player\"""#,
                    r#"media.name = "A""#,
                ],
            ),
            stream(2, &[r#"media.name = "Peak detect""#]),
            stream(3, &[r#"application.process.id = "42""#]),
            stream(4, &[r#"application.process.binary = "shellwiz""#]),
            stream(5, &[r#"media.role = "event""#, r#"application.name = "x""#]),
            stream(6, &[]),
            "Sink Input #7\n\tSink: 4\n".to_owned(),
        ]
        .join("\n");
        let names: Vec<_> = parse_streams(&list, 42)
            .into_iter()
            .map(|stream| stream.name)
            .collect();
        assert_eq!(names, [r#"The "Player""#, "System sounds", "Unknown app"]);
    }

    #[test]
    fn only_output_stream_and_default_events_cause_a_read() {
        for event in [
            "Event 'change' on sink #52",
            "Event 'new' on sink-input #64",
            "Event 'change' on server #4294967295",
        ] {
            assert!(is_change(event), "{event}");
        }
        for event in [
            "Event 'new' on client #81",
            "Event 'change' on source #52",
            "Event 'new' on source-output #3",
        ] {
            assert!(!is_change(event), "{event}");
        }
    }

    #[test]
    fn an_old_pactl_is_told_apart_from_a_missing_server() {
        assert_eq!(failure("No valid command specified."), Problem::OldPactl);
        assert_eq!(
            failure("Connection failure: Connection refused"),
            Problem::NoServer
        );
    }
}
