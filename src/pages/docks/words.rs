//! What the service's words mean, and which answers a device can get.
use super::{Answer, Dock};

pub fn level(level: &str) -> Option<&'static str> {
    Some(match level {
        "none" => "Anything that is plugged in works right away, without being asked.",
        "user" => "A new device works only after you allow it.",
        "secure" => {
            "A new device works only after you allow it, and has to prove that it is the same one later."
        }
        "dponly" => "Only displays work through this port. Other devices stay off.",
        "usbonly" => "Only displays and the USB ports of a dock work through this port.",
        "nopcie" => "Devices that need the inside of the computer stay off.",
        _ => return None,
    })
}

fn connected(dock: &Dock) -> bool {
    !matches!(dock.status.as_str(), "disconnected" | "")
}

pub fn state(dock: &Dock) -> &'static str {
    let always = dock.stored && dock.policy == "auto";
    match dock.status.as_str() {
        "authorized" if always => "Connected, always allowed",
        "authorized" => "Connected, allowed",
        "connected" => "Connected, not allowed yet",
        "connecting" | "authorizing" => "Connecting",
        "auth-error" => "Connected, but it could not be allowed",
        _ if always => "Not connected, always allowed",
        _ => "Not connected",
    }
}

pub fn can(dock: &Dock, answer: Answer) -> bool {
    let waiting = matches!(dock.status.as_str(), "connected" | "auth-error");
    match answer {
        Answer::Once => waiting,
        Answer::Always => (waiting || connected(dock) || dock.stored) && dock.policy != "auto",
        Answer::Never => dock.stored,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_follow_what_the_device_is() {
        let dock = |status: &str, stored, policy: &str| Dock {
            status: status.into(),
            stored,
            policy: policy.into(),
            ..Dock::default()
        };
        let can = |dock: &Dock| {
            [Answer::Once, Answer::Always, Answer::Never].map(|answer| can(dock, answer))
        };
        assert_eq!(can(&dock("connected", false, "")), [true, true, false]);
        assert_eq!(can(&dock("authorized", false, "")), [false, true, false]);
        assert_eq!(can(&dock("authorized", true, "auto")), [false, false, true]);
        assert_eq!(
            can(&dock("disconnected", true, "manual")),
            [false, true, true]
        );
        assert_eq!(can(&dock("disconnected", false, "")), [false, false, false]);
        assert!(level("user").is_some() && level("new-word").is_none());
    }
}
