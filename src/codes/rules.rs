//! What a code may be, and the apps where codes are off. The window manager
//! builds this file too.

use super::{
    fill,
    keeper::{Keeper, LONGEST, Stroke},
};
use std::time::Instant;

/// Terminals, password managers and remote desktops, by the name of the app.
pub const OFF_AT_FIRST: &[&str] = &[
    "alacritty",
    "foot",
    "footclient",
    "ghostty",
    "gnome-terminal",
    "gnome-terminal-server",
    "kgx",
    "kitty",
    "konsole",
    "lxterminal",
    "mate-terminal",
    "ptyxis",
    "qterminal",
    "rxvt",
    "st",
    "terminal",
    "terminator",
    "tilix",
    "urxvt",
    "uxterm",
    "wezterm",
    "xfce4-terminal",
    "xterm",
    "blackbox",
    "cool-retro-term",
    "guake",
    "roxterm",
    "sakura",
    "tabby",
    "tilda",
    "warp",
    "yakuake",
    "mintty",
    "openconsole",
    "wezterm-gui",
    "cmd",
    "conhost",
    "powershell",
    "pwsh",
    "putty",
    "windowsterminal",
    "1password",
    "bitwarden",
    "enpass",
    "keepass",
    "keepass2",
    "keepassxc",
    "keeper",
    "nordpass",
    "proton pass",
    "qtpass",
    "seahorse",
    "secrets",
    "consent",
    "credentialuibroker",
    "gcr-prompter",
    "pinentry",
    "pinentry-gnome3",
    "pinentry-gtk-2",
    "pinentry-qt",
    "polkit-gnome-authentication-agent-1",
    "polkit-kde-authentication-agent-1",
    "polkit-mate-authentication-agent-1",
    "anydesk",
    "connections",
    "mstsc",
    "remmina",
    "remote-viewer",
    "rustdesk",
    "teamviewer",
    "virt-manager",
    "virt-viewer",
    "vncviewer",
    "wlfreerdp",
    "xfreerdp",
    "boxes",
    "gnome-boxes",
    "moonlight",
    "msrdc",
    "nxplayer",
    "parsecd",
    "virtualbox machine",
    "vmconnect",
];

/// The most codes there can be, so that they all fit in one message.
const MOST: usize = 200;

/// The name of an app without what only some systems put around it.
pub fn name(app: &str) -> String {
    let app = app.trim().to_lowercase();
    let cut = app
        .strip_suffix(".exe")
        .or_else(|| app.strip_suffix(".desktop"));
    cut.map(str::to_owned).unwrap_or(app)
}

/// Whether codes are off for an app. `off` holds names from `name`, and also
/// covers names with a domain, such as `org.gnome.Terminal`. An app without a
/// name cannot be checked, so codes are off there.
pub fn is_off(app: &str, off: &[String]) -> bool {
    let app = name(app);
    if app.is_empty() {
        return true;
    }
    let last = app.rsplit('.').next().unwrap_or(&app);
    off.iter().any(|one| *one == app || one == last)
}

/// Why a code and its text cannot be saved. `others` are the other codes.
pub fn refused<'a>(
    code: &str,
    text: &str,
    others: impl Iterator<Item = &'a str> + Clone,
) -> Option<String> {
    let length = code.chars().count();
    if !(2..=LONGEST).contains(&length) {
        return Some(format!("A code has 2 to {LONGEST} characters."));
    }
    if code
        .chars()
        .any(|one| one.is_whitespace() || one.is_control())
    {
        return Some("A code cannot have spaces or line breaks.".into());
    }
    if text.is_empty() {
        return Some("Write the text that the code becomes.".into());
    }
    if text.chars().count() > fill::LONGEST {
        return Some(format!(
            "The text has at most {} characters.",
            fill::LONGEST
        ));
    }
    if others.clone().count() >= MOST {
        return Some(format!("There can be at most {MOST} codes."));
    }
    for other in others {
        if other == code {
            return Some(format!("“{code}” is already in the list."));
        }
        if let Some((first, later)) = in_the_way(code, other) {
            return Some(format!(
                "“{first}” would be replaced before “{later}” is typed to the end."
            ));
        }
    }
    None
}

/// The one of two codes that is complete while the other one is being typed,
/// and that other one.
fn in_the_way<'a>(one: &'a str, other: &'a str) -> Option<(&'a str, &'a str)> {
    [(one, other), (other, one)]
        .into_iter()
        .find(|(first, later)| {
            let mut keeper = Keeper::new([*first]);
            let now = Instant::now();
            let mut letters = later.chars().peekable();
            while let Some(letter) = letters.next() {
                if keeper.press(Stroke::Char(letter), now).is_some() {
                    return letters.peek().is_some();
                }
            }
            false
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_are_matched_by_their_name() {
        let off: Vec<String> = OFF_AT_FIRST.iter().map(|app| (*app).to_owned()).collect();
        for app in [
            "foot",
            "Gnome-terminal",
            "org.gnome.Terminal",
            "org.keepassxc.KeePassXC",
            "org.remmina.Remmina",
            "WindowsTerminal.exe",
            "XTerm",
            "",
        ] {
            assert!(is_off(app, &off), "{app}");
        }
        for app in ["firefox", "org.gnome.TextEditor", "footage", "notepad.exe"] {
            assert!(!is_off(app, &off), "{app}");
        }
        assert!(!is_off("foot", &[]));
    }

    #[test]
    fn codes_that_would_never_be_reached_are_refused() {
        let others = [";a", "omw"];
        let refused = |code| refused(code, "text", others.into_iter());
        assert!(refused(";ab").is_some_and(|why| why.starts_with("“;a” would")));
        assert!(refused(";").is_some());
        assert!(refused(";a").is_some_and(|why| why.contains("already")));
        assert!(refused("x;a").is_none(), "they end at the same key");
        assert!(refused(";b").is_none());
        // Inside a word it is not replaced, so both work.
        assert!(refused("romw").is_none());
        assert!(refused("om").is_some());
    }

    #[test]
    fn a_code_and_its_text_have_limits() {
        let none = std::iter::empty::<&str>();
        assert!(refused("a b", "x", none.clone()).is_some());
        assert!(refused(&"a".repeat(33), "x", none.clone()).is_some());
        assert!(refused("ab", "", none.clone()).is_some());
        assert!(refused("ab", &"x".repeat(2001), none.clone()).is_some());
        assert!(refused("ab", "two\nlines", none).is_none());
        let full = std::iter::repeat_n(";z", MOST);
        assert!(refused("ab", "x", full).is_some());
    }
}
