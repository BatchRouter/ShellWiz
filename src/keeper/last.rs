//! The way out of a session of our own whose taskbar does not start.
use crate::{native, power_menu::Power, session};
use std::{
    process::{Command, Stdio},
    time::Duration,
};

const TITLE: &str = "The desktop could not start";
const TEXT: &str = "The desktop could not start. Sign out and choose another one.";
const BUTTON: &str = "Sign out";

/// The plainest windows there are, best first. Neither is part of this
/// program, which may be what is broken.
fn windows() -> [(&'static str, Vec<String>); 2] {
    let text = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect();
    [
        (
            "zenity",
            text(&[
                "--warning",
                "--no-wrap",
                &format!("--title={TITLE}"),
                &format!("--text={TEXT}"),
                &format!("--ok-label={BUTTON}"),
            ]),
        ),
        (
            "xmessage",
            text(&["-center", "-buttons", &format!("{BUTTON}:0"), TEXT]),
        ),
    ]
}

fn shown() -> bool {
    windows().iter().any(|(program, arguments)| {
        Command::new(program)
            .args(arguments)
            .stdin(Stdio::null())
            .status()
            .is_ok()
    })
}

/// Asks until the session is over. With nothing to ask with, signs out.
pub fn way_out() {
    crate::log("The desktop could not start. Offering to sign out.");
    loop {
        let asked = shown();
        if let Err(error) = session::power(Power::SignOut) {
            crate::log(&error);
        }
        if !asked {
            return;
        }
        // The session ends this process. While it does not, ask again.
        std::thread::sleep(Duration::from_secs(20));
        if x11rb::connect(None).is_err() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
            return;
        }
        native::wake();
    }
}
