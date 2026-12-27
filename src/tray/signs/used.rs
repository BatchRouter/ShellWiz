//! What to say about a microphone, camera or screen in use.
use crate::pages::permissions::shared::{Kind, Use};

pub const KINDS: [Kind; 3] = [Kind::Microphone, Kind::Camera, Kind::Screen];

/// The apps that use one of them, each once.
pub fn apps(uses: &[Use], kind: Kind) -> String {
    let mut names: Vec<&str> = uses
        .iter()
        .filter(|used| used.kind == kind)
        .map(|used| used.name.as_str())
        .collect();
    names.sort_unstable();
    names.dedup();
    names.join(", ")
}

pub fn title(kind: Kind, muted: bool) -> &'static str {
    match kind {
        Kind::Microphone if muted => "Microphone in use, muted",
        Kind::Microphone => "Microphone in use",
        Kind::Camera => "Camera in use",
        _ => "Screen is being shared",
    }
}

/// Whether `pactl get-source-mute` says it is off.
pub fn muted(answer: &str) -> bool {
    answer.trim().ends_with("yes")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_are_named_once() {
        let used = |kind, name: &str| Use {
            kind,
            app: String::new(),
            name: name.into(),
        };
        let uses = [
            used(Kind::Microphone, "Chat"),
            used(Kind::Camera, "Chat"),
            used(Kind::Microphone, "Recorder"),
            used(Kind::Microphone, "Chat"),
        ];
        assert_eq!(apps(&uses, Kind::Microphone), "Chat, Recorder");
        assert_eq!(apps(&uses, Kind::Screen), "");
        assert!(muted("Mute: yes\n") && !muted("Mute: no\n"));
    }
}
