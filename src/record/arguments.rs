//! What the recorder program is started with. Every word is one argument, and
//! no shell ever reads them.

use super::{Area, RATE};
use std::path::Path;

/// Where the pictures come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture {
    /// A part of the X screen.
    Part(Area),
    /// One window of the X server, which is this large.
    Window { id: isize, size: [i32; 2] },
    /// Pictures of this size that we write into the recorder.
    Fed([usize; 2]),
}

pub struct Request<'a> {
    pub picture: Picture,
    pub pointer: bool,
    /// The device that plays the sound of the computer.
    pub sound: Option<&'a str>,
    pub microphone: bool,
    /// `opusenc`, or `vorbisenc` where that is all there is.
    pub codec: &'a str,
    pub file: &'a Path,
}

/// The parts that are needed, with what they are for.
fn parts(picture: Picture, sound: bool, microphone: bool) -> Vec<(&'static str, &'static str)> {
    let mut parts = vec![
        ("webmmux", "the video format"),
        ("vp8enc", "the video format"),
        ("videoconvert", "the video format"),
        ("filesink", "saving"),
    ];
    if let Picture::Fed(_) = picture {
        parts.extend([
            ("fdsrc", "screen capture"),
            ("rawvideoparse", "screen capture"),
        ]);
    } else {
        parts.push(("ximagesrc", "screen capture"));
    }
    if sound || microphone {
        parts.extend([
            ("pulsesrc", "sound capture"),
            ("audioconvert", "sound capture"),
            ("audioresample", "sound capture"),
        ]);
    }
    if sound && microphone {
        parts.push(("audiomixer", "sound capture"));
    }
    parts
}

/// What is not there, in plain words and each once.
pub fn missing(
    picture: Picture,
    sound: bool,
    microphone: bool,
    mut exists: impl FnMut(&str) -> bool,
) -> Vec<&'static str> {
    let mut missing = Vec::new();
    for (part, what) in parts(picture, sound, microphone) {
        if !missing.contains(&what) && !exists(part) {
            missing.push(what);
        }
    }
    if (sound || microphone) && !exists("opusenc") && !exists("vorbisenc") {
        missing.push("the sound format");
    }
    missing
}

fn words(out: &mut Vec<String>, text: &str) {
    out.extend(text.split_whitespace().map(str::to_owned));
}

/// Video needs even sides.
fn even(length: i32) -> i32 {
    (length & !1).max(2)
}

fn source(out: &mut Vec<String>, picture: Picture, pointer: bool) {
    match picture {
        Picture::Part([left, top, right, bottom]) => {
            let (width, height) = (even(right - left), even(bottom - top));
            words(out, "ximagesrc use-damage=false");
            out.push(format!("show-pointer={pointer}"));
            out.push(format!("startx={left}"));
            out.push(format!("starty={top}"));
            // The last pixel that is taken.
            out.push(format!("endx={}", left + width - 1));
            out.push(format!("endy={}", top + height - 1));
            out.push("!".into());
            out.push(format!("video/x-raw,framerate={RATE}/1"));
        }
        Picture::Window { id, size } => {
            words(out, "ximagesrc use-damage=false");
            out.push(format!("show-pointer={pointer}"));
            out.push(format!("xid={id}"));
            out.push("!".into());
            out.push(format!("video/x-raw,framerate={RATE}/1"));
            let [right, bottom] = size.map(|side| side & 1);
            if right + bottom > 0 {
                out.push("!".into());
                out.push("videocrop".into());
                out.push(format!("right={right}"));
                out.push(format!("bottom={bottom}"));
            }
        }
        Picture::Fed([width, height]) => {
            words(out, "fdsrc fd=0");
            out.push(format!("blocksize={}", width * height * 4));
            words(out, "! rawvideoparse format=rgba");
            out.push(format!("width={width}"));
            out.push(format!("height={height}"));
            out.push(format!("framerate={RATE}/1"));
        }
    }
}

pub fn arguments(request: &Request<'_>) -> Vec<String> {
    let mut out = Vec::new();
    // Quiet, and an interrupt finishes the file.
    // Unbuffered, so that little is lost when the program is ended for us.
    words(
        &mut out,
        "-q -e webmmux name=out ! filesink buffer-mode=unbuffered",
    );
    out.push(format!("location={}", request.file.to_string_lossy()));
    source(&mut out, request.picture, request.pointer);
    words(&mut out, "! videoconvert ! video/x-raw,format=I420 ! queue");
    words(&mut out, "! vp8enc deadline=1 cpu-used=8 threads=2");
    words(
        &mut out,
        "end-usage=vbr target-bitrate=4000000 keyframe-max-dist=60",
    );
    words(&mut out, "! queue ! out.");
    let microphone = request.microphone.then_some(None);
    let inputs: Vec<Option<&str>> = request
        .sound
        .map(Some)
        .into_iter()
        .chain(microphone)
        .collect();
    let both = inputs.len() > 1;
    for device in &inputs {
        words(&mut out, "pulsesrc");
        if let Some(device) = device {
            out.push(format!("device={device}"));
        }
        words(&mut out, "! audioconvert ! audioresample ! queue");
        if both {
            words(&mut out, "! mix.");
        } else {
            out.extend(["!".into(), request.codec.to_owned()]);
            words(&mut out, "! queue ! out.");
        }
    }
    if both {
        words(&mut out, "audiomixer name=mix ! audioconvert");
        out.extend(["!".into(), request.codec.to_owned()]);
        words(&mut out, "! queue ! out.");
    }
    out
}
