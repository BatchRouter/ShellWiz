//! A program that was ended or ended itself leaves a video without its length
//! and its index. Copying it once through gives it both, with nothing encoded
//! anew. The X server ends the program when the screen shrinks under it.

use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const PATIENCE: Duration = Duration::from_secs(30);

fn arguments(from: &Path, to: &Path, sound: bool) -> Vec<String> {
    let text = |words: &str| {
        words
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let mut out = text("-q filesrc");
    out.push(format!("location={}", from.to_string_lossy()));
    out.extend(text("! matroskademux name=in webmmux name=out ! filesink"));
    out.push(format!("location={}", to.to_string_lossy()));
    out.extend(text("in.video_0 ! queue ! out.video_0"));
    if sound {
        out.extend(text("in.audio_0 ! queue ! out.audio_0"));
    }
    out
}

fn copied(arguments: &[String]) -> bool {
    let Ok(mut copy) = Command::new("gst-launch-1.0")
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let began = Instant::now();
    while began.elapsed() < PATIENCE {
        match copy.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => thread::sleep(Duration::from_millis(100)),
            Err(_) => break,
        }
    }
    let _ = copy.kill();
    let _ = copy.wait();
    false
}

/// Replaces our own file with a whole one. The old one stays when that fails.
pub fn repair(file: &Path, sound: bool) {
    let whole = file.with_extension("part");
    // Nobody else's file is written over.
    if fs::File::create_new(&whole).is_err() {
        return;
    }
    if copied(&arguments(file, &whole, sound))
        && fs::metadata(&whole).is_ok_and(|known| known.len() > 0)
        && fs::rename(&whole, file).is_ok()
    {
        return;
    }
    crate::log("The recording could not be made whole.");
    let _ = fs::remove_file(whole);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_is_only_taken_from_a_video_that_has_it() {
        let line = |sound| arguments(Path::new("/a b"), Path::new("/c"), sound).join(" ");
        assert!(line(false).starts_with("-q filesrc location=/a b ! matroskademux name=in"));
        assert!(!line(false).contains("audio_0") && line(true).contains("in.audio_0"));
    }
}
