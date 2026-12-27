//! The shortcuts from Settings, in our own session. In other desktops their
//! own programs listen to them.
use crate::{
    app::glance::{self, Glance},
    commands, control,
    deeds::{self, Deed, Go, OnWindow, Side},
    layouts::Command as Part,
    model::Action,
    native,
    pages::{self, monitors::Light, shortcut_keys as shortcuts},
    panels::players::Command as Press,
    session,
    shots::Take,
    window::Op,
    wm::ours::{
        self, Ask,
        messages::{Keyboard, Written},
    },
};
use std::{
    os::fd::OwnedFd,
    process::Command,
    sync::{Mutex, PoisonError},
    thread,
};
use zbus::zvariant;

/// Shortcuts of the taskbar itself have other numbers.
const FIRST: i32 = 0x10000;
/// Percent for one press.
const STEP: i8 = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Do {
    Deed(Deed),
    /// One from the list in `commands.rs`.
    Command(&'static str),
    /// A page of Settings.
    Page(&'static str),
    /// The app that was chosen for this.
    App(&'static str),
    Run(String),
    PowerButton,
}

/// What an action on the Shortcuts page does here.
fn known(action: &str) -> Option<Do> {
    let window = |what| Some(Do::Deed(Deed::Window(what)));
    let number = |text: &str| text.parse::<usize>().ok()?.checked_sub(1);
    if let Some(place) = action.strip_prefix("switch-to-workspace-").and_then(number) {
        return Some(Do::Deed(Deed::Workspace(Go::To(place))));
    }
    if let Some(place) = action.strip_prefix("move-to-workspace-").and_then(number) {
        return window(OnWindow::Carry(Go::To(place)));
    }
    let deed = match action {
        "volume-up" | "volume-up-quiet" => Deed::Volume(STEP),
        "volume-down" | "volume-down-quiet" => Deed::Volume(-STEP),
        "volume-mute" | "mute-quiet" => Deed::Mute,
        "mic-mute" => Deed::Microphone,
        "play" => Deed::Music(Press::Toggle),
        "next" => Deed::Music(Press::Next),
        "previous" => Deed::Music(Press::Previous),
        "pause" | "stop" => Deed::Pause,
        "screen-brightness-up" => Deed::Light(Light::Screen, STEP),
        "screen-brightness-down" => Deed::Light(Light::Screen, -STEP),
        "kbd-brightness-up" => Deed::Light(Light::Keyboard, 10),
        "kbd-brightness-down" => Deed::Light(Light::Keyboard, -10),
        "kbd-brightness-toggle" => Deed::KeyboardLight,
        "screenshot" => Deed::Shot(Take::Pick),
        "area-screenshot" => Deed::Shot(Take::Area),
        "window-screenshot" => Deed::Shot(Take::Window),
        "screenshot-clip" => Deed::Shot(Take::CopyScreen),
        "area-screenshot-clip" => Deed::Shot(Take::CopyArea),
        "window-screenshot-clip" => Deed::Shot(Take::CopyWindow),
        "switch-to-workspace-left" => Deed::Workspace(Go::Back),
        "switch-to-workspace-right" => Deed::Workspace(Go::Next),
        "close" => return window(OnWindow::Op(Op::Close)),
        "minimize" => return window(OnWindow::Op(Op::Minimize)),
        "maximize" => return window(OnWindow::Op(Op::Maximize)),
        "unmaximize" => return window(OnWindow::Op(Op::Restore)),
        "toggle-maximized" => return window(OnWindow::Size),
        "push-tile-left" | "move-to-side-w" => return window(OnWindow::Part(Part::Left)),
        "push-tile-right" | "move-to-side-e" => return window(OnWindow::Part(Part::Right)),
        "move-to-corner-nw" => return window(OnWindow::Part(Part::TopLeft)),
        "move-to-corner-ne" => return window(OnWindow::Part(Part::TopRight)),
        "move-to-corner-sw" => return window(OnWindow::Part(Part::BottomLeft)),
        "move-to-corner-se" => return window(OnWindow::Part(Part::BottomRight)),
        "move-to-center" => return window(OnWindow::Center),
        "move-to-monitor-left" => return window(OnWindow::Display(Side::Left)),
        "move-to-monitor-right" => return window(OnWindow::Display(Side::Right)),
        "move-to-monitor-up" => return window(OnWindow::Display(Side::Above)),
        "move-to-monitor-down" => return window(OnWindow::Display(Side::Below)),
        "move-to-workspace-left" => return window(OnWindow::Carry(Go::Back)),
        "move-to-workspace-right" => return window(OnWindow::Carry(Go::Next)),
        "toggle-above" => return window(OnWindow::OnTop),
        "toggle-on-all-workspaces" => return window(OnWindow::Everywhere),
        "show-desktop" => return Some(Do::Command("show-desktop")),
        "panel-run-dialog" | "search" => return Some(Do::Command("start")),
        "screensaver" => return Some(Do::Command("lock")),
        "suspend" => return Some(Do::Command("sleep")),
        // Nobody should lose their work to one press.
        "logout" | "shutdown" => return Some(Do::Command("power")),
        "home" => return Some(Do::Command("files")),
        "battery" => return Some(Do::Page("power")),
        "terminal" => return Some(Do::App("Terminal")),
        "www" => return Some(Do::App("Web browser")),
        "email" => return Some(Do::App("Mail")),
        "calculator" => return Some(Do::App("Calculator")),
        _ => return None,
    };
    Some(Do::Deed(deed))
}

/// Whether something happens here when that action is asked for. The window
/// manager has the ones for layouts itself.
pub fn does(action: &str) -> bool {
    known(action).is_some() || action.starts_with("switch-input-source")
}

/// Special keys, which nobody has to choose first, and what people know from
/// elsewhere for the case that the settings have no place for it.
fn built_in() -> Vec<(&'static str, Do)> {
    let deeds = [
        ("XF86AudioRaiseVolume", Deed::Volume(STEP)),
        ("XF86AudioLowerVolume", Deed::Volume(-STEP)),
        ("<Shift>XF86AudioRaiseVolume", Deed::Volume(1)),
        ("<Shift>XF86AudioLowerVolume", Deed::Volume(-1)),
        ("XF86AudioMute", Deed::Mute),
        ("XF86AudioMicMute", Deed::Microphone),
        ("XF86AudioPlay", Deed::Music(Press::Toggle)),
        ("XF86AudioPause", Deed::Pause),
        ("XF86AudioStop", Deed::Pause),
        ("XF86AudioNext", Deed::Music(Press::Next)),
        ("XF86AudioPrev", Deed::Music(Press::Previous)),
        ("XF86MonBrightnessUp", Deed::Light(Light::Screen, STEP)),
        ("XF86MonBrightnessDown", Deed::Light(Light::Screen, -STEP)),
        ("<Shift>XF86MonBrightnessUp", Deed::Light(Light::Screen, 1)),
        (
            "<Shift>XF86MonBrightnessDown",
            Deed::Light(Light::Screen, -1),
        ),
        ("XF86KbdBrightnessUp", Deed::Light(Light::Keyboard, 10)),
        ("XF86KbdBrightnessDown", Deed::Light(Light::Keyboard, -10)),
        ("XF86KbdLightOnOff", Deed::KeyboardLight),
        ("<Super>Left", Deed::Window(OnWindow::Part(Part::Left))),
        ("<Super>Right", Deed::Window(OnWindow::Part(Part::Right))),
        ("Print", Deed::Shot(Take::Pick)),
        ("<Shift>Print", Deed::Shot(Take::Area)),
        ("<Alt>Print", Deed::Shot(Take::Window)),
        // With Alt held, some keyboards call the key this.
        ("<Alt>Sys_Req", Deed::Shot(Take::Window)),
    ];
    let others = [
        ("XF86PowerOff", Do::PowerButton),
        ("XF86ScreenSaver", Do::Command("lock")),
        ("XF86Search", Do::Command("start")),
        ("XF86Explorer", Do::Command("files")),
        ("XF86Calculator", Do::App("Calculator")),
        ("XF86HomePage", Do::App("Web browser")),
        ("XF86WWW", Do::App("Web browser")),
        ("XF86Mail", Do::App("Mail")),
        ("<Super>b", Do::Command("taskbar")),
        ("<Super><Shift>b", Do::Command("desktop")),
        ("<Super>l", Do::Command("lock")),
        ("<Super>e", Do::Command("files")),
        ("<Super>v", Do::Command("clipboard")),
        ("<Super>period", Do::Command("emoji")),
        ("<Super>semicolon", Do::Command("emoji")),
        ("<Super><Shift>r", Do::Command("record")),
    ];
    let deeds = deeds.into_iter().map(|(keys, deed)| (keys, Do::Deed(deed)));
    deeds.chain(others).collect()
}

/// Every shortcut with what it does. The window manager takes the first one
/// that fits, so what somebody chose wins.
fn wanted() -> Vec<(String, Do)> {
    let rows = match shortcuts::load() {
        Ok(data) => data.rows,
        Err(error) => {
            crate::log(&error);
            Vec::new()
        }
    };
    let chosen = rows.into_iter().filter_map(|row| {
        let what = match row.own {
            Some((_, command)) if command.trim().is_empty() => return None,
            Some((_, command)) => Do::Run(command),
            None => known(row.action)?,
        };
        Some(row.keys.into_iter().map(move |keys| (keys, what.clone())))
    });
    let built_in = built_in().into_iter();
    let built_in = built_in.map(|(keys, what)| (keys.to_owned(), what));
    chosen.flatten().chain(built_in).collect()
}

/// Says what changed about the locks and the layout. The first time is only how
/// they are.
pub fn heard(now: Keyboard) {
    static LAST: Mutex<Option<Keyboard>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(text) = last.as_ref().and_then(|last| news(last, &now)) {
        glance::show(Glance::keys(text));
    }
    *last = Some(now);
}

fn news(last: &Keyboard, now: &Keyboard) -> Option<String> {
    let lock = |name: &str, on: bool| format!("{name} {}", if on { "on" } else { "off" });
    if last.caps != now.caps {
        Some(lock("Caps Lock", now.caps))
    } else if last.num != now.num {
        Some(lock("Num Lock", now.num))
    } else {
        (last.layout != now.layout).then(|| now.layout.clone())
    }
}

static NOW: Mutex<Vec<Do>> = Mutex::new(Vec::new());

/// Tells our window manager about all of them, now and after every change.
pub fn follow() {
    for schema in shortcuts::places() {
        thread::spawn(move || control::watch(schema, None, |_| share()));
    }
    thread::spawn(|| match take_power_button() {
        // It stays ours for as long as this program runs.
        Ok(button) => std::mem::forget(button),
        Err(error) => crate::log(&format!("The power button stays with the system: {error}")),
    });
}

fn share() {
    let Some(ours) = ours::get() else { return };
    let all = wanted();
    // Two threads can come here at once, and the numbers must fit the list.
    let mut now = NOW.lock().unwrap_or_else(PoisonError::into_inner);
    let keys = all.iter().zip(FIRST..).map(|((keys, what), id)| Written {
        id,
        keys: keys.clone(),
        repeats: matches!(what, Do::Deed(deed) if deed.repeats()),
        locked: match what {
            Do::Deed(deed) => deed.harmless(),
            other => *other == Do::PowerButton,
        },
    });
    let keys = keys.collect();
    if let Err(error) = ours.ask(&Ask::Written { keys }) {
        crate::log(&error);
    }
    *now = all.into_iter().map(|(_, what)| what).collect();
}

/// Without this, the login service shuts the computer down at once.
fn take_power_button() -> zbus::Result<OwnedFd> {
    const LOGIN: &str = "org.freedesktop.login1";
    let why = "The person chooses what the power button does";
    let reply = control::system_bus()?.call_method(
        Some(LOGIN),
        "/org/freedesktop/login1",
        Some("org.freedesktop.login1.Manager"),
        "Inhibit",
        &("handle-power-key", "Taskbar", why, "block"),
    )?;
    let held: zvariant::OwnedFd = reply.body().deserialize()?;
    Ok(held.into())
}

/// A shortcut was pressed. Returns whether it is one of these.
pub fn pressed(id: i32) -> bool {
    let Some(place) = id
        .checked_sub(FIRST)
        .and_then(|id| usize::try_from(id).ok())
    else {
        return false;
    };
    let what = {
        let now = NOW.lock().unwrap_or_else(PoisonError::into_inner);
        now.get(place).cloned()
    };
    if let Some(what) = what {
        carry_out(what);
    }
    true
}

fn carry_out(what: Do) {
    match what {
        Do::Deed(deed) => deeds::ask(deed),
        Do::Command(id) => command(id),
        Do::Page(id) => request(pages::code(id)),
        Do::PowerButton => power_button(),
        Do::App(job) => aside(move || pages::apps::start_usual(job)),
        Do::Run(command) => aside(move || {
            let mut shell = Command::new("sh");
            shell.args(["-c", &command]);
            crate::catalog::detach(shell)
        }),
    }
}

fn aside(work: impl FnOnce() -> Result<(), String> + Send + 'static) {
    thread::spawn(move || {
        if let Err(error) = work() {
            crate::log(&error);
        }
    });
}

fn request(code: Option<usize>) {
    if let Some(code) = code {
        native::request(code as i32);
        native::wake();
    }
}

fn command(id: &str) {
    let all = || commands::ALL.iter();
    match all().find(|command| command.id == id).map(|c| &c.action) {
        // The taskbar stands still while the screen is locked.
        Some(&Action::Power(power)) => aside(move || session::power(power)),
        _ => request(commands::code(id)),
    }
}

/// Where desktops keep the choice for the power button.
const POWER_BUTTON: [(&str, &str); 2] = [
    ("org.cinnamon.settings-daemon.plugins.power", "button-power"),
    (
        "org.gnome.settings-daemon.plugins.power",
        "power-button-action",
    ),
];

fn power_button() {
    aside(|| {
        let mut places = POWER_BUTTON.iter();
        let chosen = places.find_map(|(schema, key)| control::get(schema, key).ok());
        let locked = ours::get().is_some_and(|ours| ours.desk().locked);
        if let Some(id) = on_power_button(chosen.as_deref().map(control::plain), locked) {
            command(id);
        }
        Ok(())
    });
}

/// The command for it.
fn on_power_button(chosen: Option<&str>, locked: bool) -> Option<&'static str> {
    Some(match chosen {
        Some("nothing") => return None,
        // Nobody can answer a question there.
        _ if locked => "sleep",
        Some("suspend" | "hibernate") => "sleep",
        Some("shutdown") => "shut-down",
        Some("blank") => "lock",
        _ => "power",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn actions_from_the_settings_are_known() {
        assert_eq!(known("volume-up"), Some(Do::Deed(Deed::Volume(5))));
        let third = Do::Deed(Deed::Workspace(Go::To(2)));
        assert_eq!(known("switch-to-workspace-3"), Some(third));
        let back = Do::Deed(Deed::Window(OnWindow::Carry(Go::Back)));
        assert_eq!(known("move-to-workspace-left"), Some(back));
        for other in [
            "switch-to-workspace-0",
            "switch-to-workspace-up",
            "eject",
            "",
        ] {
            assert_eq!(known(other), None, "{other}");
        }
        assert!(does("switch-input-source") && !does("eject"));
        let window = Do::Deed(Deed::Shot(Take::Window));
        assert_eq!(known("window-screenshot"), Some(window));
    }

    #[test]
    fn every_command_and_page_exists() {
        let actions = shortcuts::actions();
        let known = actions.filter_map(known);
        for what in known.chain(built_in().into_iter().map(|(_, what)| what)) {
            match what {
                Do::Command(id) => assert!(commands::code(id).is_some(), "{id}"),
                Do::Page(id) => assert!(pages::code(id).is_some(), "{id}"),
                _ => {}
            }
        }
    }

    #[test]
    fn built_in_keys_are_there_once() {
        let all = built_in();
        let keys: HashSet<_> = all.iter().map(|(keys, _)| keys).collect();
        assert_eq!(keys.len(), all.len());
    }

    #[test]
    fn a_lock_or_another_layout_is_news() {
        let of = |layout: &str, caps| Keyboard {
            layout: layout.into(),
            caps,
            num: false,
        };
        let start = of("Swedish", false);
        assert_eq!(news(&start, &start), None);
        let caps = news(&start, &of("Swedish", true));
        assert_eq!(caps.as_deref(), Some("Caps Lock on"));
        let layout = news(&start, &of("English (US)", false));
        assert_eq!(layout.as_deref(), Some("English (US)"));
    }

    #[test]
    fn the_power_button_asks_unless_something_else_was_chosen() {
        assert_eq!(on_power_button(None, false), Some("power"));
        assert_eq!(on_power_button(Some("interactive"), false), Some("power"));
        assert_eq!(on_power_button(Some("shutdown"), false), Some("shut-down"));
        assert_eq!(on_power_button(Some("shutdown"), true), Some("sleep"));
        assert_eq!(on_power_button(Some("nothing"), true), None);
    }
}
