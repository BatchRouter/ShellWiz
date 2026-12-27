//! `kill` and a name: which programs of this person may be ended.
use super::super::*;
use super::extra::{Do, Extra};
use super::state::Shows;

/// Parts of the system that are never offered, by their whole name.
const PARTS: [&str; 33] = [
    "init",
    "x",
    "xorg",
    "xwayland",
    "lightdm",
    "gdm",
    "sddm",
    "mutter",
    "marco",
    "nm-applet",
    "nemo-desktop",
    "sway",
    "labwc",
    "weston",
    "wayfire",
    "hyprland",
    "niri",
    "openbox",
    "i3",
    "ssh-agent",
    "gpg-agent",
    "kded5",
    "explorer",
    "dwm",
    "winlogon",
    "csrss",
    "services",
    "lsass",
    "svchost",
    "smss",
    "wininit",
    "sihost",
    "audiodg",
];
/// And those known by how their name begins.
const FAMILIES: [&str; 38] = [
    "shellwiz",
    "wiz-windows",
    "wiz-lock",
    "systemd",
    "dbus",
    "cinnamon",
    "muffin",
    "csd-",
    "gnome-session",
    "gnome-shell",
    "gnome-keyring",
    "gsd-",
    "xfce4-session",
    "xfwm",
    "mate-session",
    "lxsession",
    "plasma",
    "startplasma",
    "gdm-",
    "lxqt-",
    "budgie-",
    "cosmic-",
    "ibus-",
    "fcitx",
    "kwin",
    "ksmserver",
    "pipewire",
    "wireplumber",
    "pulseaudio",
    "networkmanager",
    "wpa_supplicant",
    "bluetooth",
    "gvfs",
    "at-spi",
    "xdg-desktop-portal",
    "xdg-document",
    "xdg-permission",
    "polkit",
];
/// How many matching programs are listed.
const MOST: usize = 8;

#[cfg(any(target_os = "linux", test))]
/// What the system says about a process.
#[derive(Clone, Debug)]
pub(in crate::surfaces) struct Facts {
    pub pid: u32,
    pub parent: u32,
    pub user: u32,
    /// Its own name and that of its file.
    pub names: Vec<String>,
    /// What it was started with.
    pub line: String,
    /// Tells it from a later one with the same number.
    pub started: String,
}

#[cfg(any(target_os = "linux", test))]
/// The shell that is looking.
pub(in crate::surfaces) struct Me {
    pub pid: u32,
    pub user: u32,
}

#[derive(Clone)]
pub(in crate::surfaces) struct Program {
    pub name: String,
    #[cfg(any(target_os = "linux", test))]
    pub processes: Vec<(u32, String)>,
    /// What the first of them was started with.
    pub line: String,
    /// The windows that close with it.
    pub windows: Vec<String>,
    /// Names its windows go by.
    pub apps: Vec<String>,
    #[cfg(not(target_os = "linux"))]
    pub tasks: Vec<Task>,
}

pub(crate) fn part_of_the_system(name: &str) -> bool {
    let name = name.to_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    PARTS.contains(&name) || FAMILIES.iter().any(|start| name.starts_with(start))
}

#[cfg(any(target_os = "linux", test))]
/// Whether a process must never be offered. `above` are the processes that
/// started the shell, which hold the session.
pub(in crate::surfaces) fn never_offered(facts: &Facts, me: &Me, above: &[u32]) -> bool {
    facts.pid <= 1
        || facts.pid == me.pid
        || facts.user != me.user
        || above.contains(&facts.pid)
        || facts.names.is_empty()
        || facts.names.iter().any(|name| part_of_the_system(name))
}

#[cfg(any(target_os = "linux", test))]
/// The processes that started `pid`, up to the first one.
pub(in crate::surfaces) fn above(all: &[Facts], pid: u32) -> Vec<u32> {
    let mut found = Vec::new();
    let mut next = pid;
    while let Some(facts) = all.iter().find(|facts| facts.pid == next) {
        next = facts.parent;
        if next == 0 || found.contains(&next) {
            break;
        }
        found.push(next);
    }
    found
}

#[cfg(any(target_os = "linux", test))]
/// The programs that may be ended. What a program started under its own name
/// belongs to it. Two that only share a name, such as two scripts, do not.
/// `windows` has the process, app and title of every open window.
pub(in crate::surfaces) fn offered(
    all: &[Facts],
    me: &Me,
    windows: &[(u32, String, String)],
) -> Vec<Program> {
    let above = above(all, me.pid);
    let of = |pid| all.iter().find(|facts| facts.pid == pid);
    // What another user's process started, such as the sign-in screen, holds a
    // session. The first process also takes in programs left on their own.
    let holds_a_session = |facts: &Facts| {
        facts.parent > 1 && of(facts.parent).is_some_and(|parent| parent.user != facts.user)
    };
    let mine: Vec<_> = all
        .iter()
        .filter(|facts| !never_offered(facts, me, &above) && !holds_a_session(facts))
        .collect();
    // The topmost process with the same name.
    let first = |facts: &Facts| {
        let mut first = facts.pid;
        // Never more steps than processes, even if the answers do not fit.
        for _ in 0..mine.len() {
            let up = mine
                .iter()
                .find(|other| other.pid == first)
                .and_then(|now| mine.iter().find(|other| other.pid == now.parent))
                .filter(|parent| parent.names[0] == facts.names[0]);
            match up {
                Some(parent) => first = parent.pid,
                None => break,
            }
        }
        first
    };
    let mut programs: Vec<(u32, Program)> = Vec::new();
    for facts in &mine {
        let first = first(facts);
        let at = match programs.iter().position(|(pid, _)| *pid == first) {
            Some(at) => at,
            None => {
                // The system cuts its own name of a process at 15 characters.
                let short = &facts.names[0];
                let whole = |file: &&String| short.len() >= 15 && file.starts_with(short.as_str());
                let name = facts.names.iter().skip(1).find(whole).unwrap_or(short);
                let mut program = Program::named(name);
                program.line = of(first)
                    .map(|facts| facts.line.clone())
                    .unwrap_or_default();
                programs.push((first, program));
                programs.len() - 1
            }
        };
        let program = &mut programs[at].1;
        program.processes.push((facts.pid, facts.started.clone()));
        for (_, app, title) in windows.iter().filter(|window| window.0 == facts.pid) {
            program.apps.push(app.clone());
            program.windows.push(title.clone());
        }
    }
    programs.into_iter().map(|(_, program)| program).collect()
}

impl Program {
    pub(in crate::surfaces) fn named(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            #[cfg(any(target_os = "linux", test))]
            processes: Vec::new(),
            line: String::new(),
            windows: Vec::new(),
            apps: Vec::new(),
            #[cfg(not(target_os = "linux"))]
            tasks: Vec::new(),
        }
    }

    fn matches(&self, word: &str) -> bool {
        std::iter::once(&self.name)
            .chain(&self.apps)
            .any(|name| name.to_lowercase().contains(word))
    }

    /// What goes away with it.
    pub(in crate::surfaces) fn closes(&self) -> String {
        match self.windows.len() {
            0 if self.line.is_empty() => "Runs without a window".to_owned(),
            0 => format!("Runs without a window: {}", self.line),
            1 => format!("Closes the window “{}”", self.windows[0]),
            count => format!("Closes {count} windows: {}", self.windows.join(", ")),
        }
    }
}

/// The name after `kill`, when that is what was typed.
pub(in crate::surfaces) fn asked(query: &str) -> Option<String> {
    let (first, name) = query.split_once(char::is_whitespace)?;
    let name = name.trim().to_lowercase();
    (first.eq_ignore_ascii_case("kill") && name.chars().count() >= 2).then_some(name)
}

/// The programs with this in their name, those with windows first.
pub(super) fn rows(programs: Option<&[Program]>, word: &str) -> Vec<Extra> {
    let note = |text| vec![Extra::note(Icon::Search, text, "")];
    let Some(programs) = programs else {
        return note("Looking for programs…");
    };
    let mut found: Vec<_> = programs
        .iter()
        .filter(|program| program.matches(word))
        .collect();
    if found.is_empty() {
        return note("No program of yours that can be ended has this name.");
    }
    found.sort_by_key(|program| (program.windows.is_empty(), program.name.to_lowercase()));
    found
        .into_iter()
        .take(MOST)
        .map(|program| {
            Extra::new(
                Icon::Stop,
                format!("End {}", program.name),
                program.closes(),
                Do::Show(Shows::End(program.clone())),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: Me = Me {
        pid: 50,
        user: 1000,
    };

    fn process(pid: u32, parent: u32, user: u32, name: &str) -> Facts {
        Facts {
            pid,
            parent,
            user,
            names: vec![name.to_owned()],
            line: format!("{name} --number {pid}"),
            started: "1".into(),
        }
    }

    #[test]
    fn the_system_the_shell_and_other_people_are_never_offered() {
        let mine = |name| process(100, 1, 1000, name);
        for name in [
            "shellwiz",
            "wiz-windows",
            "cinnamon-sessio",
            "cinnamon",
            "muffin",
            "Xorg",
            "Xwayland",
            "systemd",
            "dbus-daemon",
            "pipewire-pulse",
            "wireplumber",
            "pulseaudio",
            "NetworkManager",
            "nm-applet",
            "gnome-shell",
            "gvfsd-fuse",
            "xdg-desktop-portal-gtk",
            "Explorer.EXE",
            "csrss.exe",
            "gdm-x-session",
            "startplasma-x11",
            "sway",
        ] {
            assert!(never_offered(&mine(name), &ME, &[]), "{name}");
        }
        for name in ["firefox", "xed", "xterm", "python3", "exploreerr"] {
            assert!(!never_offered(&mine(name), &ME, &[]), "{name}");
        }
        assert!(never_offered(&process(100, 1, 0, "firefox"), &ME, &[]));
        assert!(never_offered(&process(100, 1, 1001, "firefox"), &ME, &[]));
        assert!(never_offered(&process(1, 0, 1000, "firefox"), &ME, &[]));
        assert!(never_offered(&process(50, 1, 1000, "other"), &ME, &[]));
        assert!(never_offered(&mine("firefox"), &ME, &[100]));
    }

    #[test]
    fn a_list_groups_one_name_and_leaves_out_what_started_the_shell() {
        let mut long = process(11, 1, 1000, "gnome-calculato");
        long.names.push("gnome-calculator".into());
        let all = [
            process(1, 0, 0, "systemd"),
            process(20, 1, 1000, "my-launcher"),
            process(50, 20, 1000, "shellwiz"),
            process(7, 50, 1000, "xed"),
            process(8, 7, 1000, "xed"),
            long,
        ];
        assert_eq!(above(&all, 50), [20, 1]);
        let windows = [(7, "Text Editor".to_owned(), "notes".to_owned())];
        let programs = offered(&all, &ME, &windows);
        let names: Vec<_> = programs.iter().map(|program| &program.name).collect();
        assert_eq!(names, ["xed", "gnome-calculator"]);
        assert_eq!(programs[0].processes.len(), 2);
        assert_eq!(programs[0].closes(), "Closes the window “notes”");
        assert!(programs[0].matches("editor") && !programs[1].matches("editor"));
    }

    #[test]
    fn programs_that_only_share_a_name_are_ended_one_by_one() {
        let all = [
            process(1, 0, 0, "systemd"),
            process(50, 1, 1000, "shellwiz"),
            process(60, 1, 1000, "python3"),
            process(61, 60, 1000, "python3"),
            process(62, 61, 1000, "python3"),
            process(70, 1, 1000, "python3"),
        ];
        let programs = offered(&all, &ME, &[]);
        let sizes: Vec<_> = programs.iter().map(|one| one.processes.len()).collect();
        assert_eq!(sizes, [3, 1]);
        assert_eq!(
            programs[1].closes(),
            "Runs without a window: python3 --number 70"
        );
    }

    #[test]
    fn what_holds_the_session_is_not_offered() {
        let all = [
            process(1, 0, 0, "systemd"),
            process(50, 1, 1000, "shellwiz"),
            process(80, 1, 0, "some-sign-in"),
            process(81, 80, 1000, "some-session"),
            process(82, 81, 1000, "xed"),
        ];
        let programs = offered(&all, &ME, &[]);
        assert_eq!(programs.len(), 1);
        assert_eq!(programs[0].name, "xed");
    }

    #[test]
    fn only_kill_and_a_name_ask_for_programs() {
        assert_eq!(asked("Kill  Fire ").as_deref(), Some("fire"));
        for text in ["kill", "kill ", "kill f", "killer app", "skill set"] {
            assert_eq!(asked(text), None, "{text}");
        }
    }
}
