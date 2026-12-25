//! `kill` and a name: which programs of this person may be ended.
use super::super::*;
use super::extra::{Do, Extra};
use super::state::Shows;

/// Parts of the system that are never offered, by their whole name.
const PARTS: [&str; 22] = [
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
const FAMILIES: [&str; 31] = [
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
    pub processes: Vec<(u32, String)>,
    /// The windows that close with it.
    pub windows: Vec<String>,
    /// Names its windows go by.
    pub apps: Vec<String>,
    #[cfg(not(target_os = "linux"))]
    pub tasks: Vec<Task>,
}

pub(super) fn part_of_the_system(name: &str) -> bool {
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
/// The programs that may be ended, with the processes of one name together.
/// `windows` has the process, app and title of every open window.
pub(in crate::surfaces) fn offered(
    all: &[Facts],
    me: &Me,
    windows: &[(u32, String, String)],
) -> Vec<Program> {
    let above = above(all, me.pid);
    let mut programs: Vec<Program> = Vec::new();
    for facts in all {
        if never_offered(facts, me, &above) {
            continue;
        }
        // The system cuts its own name of a process at 15 characters.
        let name = facts
            .names
            .iter()
            .skip(1)
            .find(|file| facts.names[0].len() >= 15 && file.starts_with(&facts.names[0]))
            .unwrap_or(&facts.names[0]);
        let at = match programs.iter().position(|program| &program.name == name) {
            Some(at) => at,
            None => {
                programs.push(Program::named(name));
                programs.len() - 1
            }
        };
        let program = &mut programs[at];
        program.processes.push((facts.pid, facts.started.clone()));
        for (_, app, title) in windows.iter().filter(|window| window.0 == facts.pid) {
            program.apps.push(app.clone());
            program.windows.push(title.clone());
        }
    }
    programs
}

impl Program {
    pub(in crate::surfaces) fn named(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            processes: Vec::new(),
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
            0 => match self.processes.len() {
                0 | 1 => "Runs without a window".to_owned(),
                count => format!("{count} processes without a window"),
            },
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
    fn only_kill_and_a_name_ask_for_programs() {
        assert_eq!(asked("Kill  Fire ").as_deref(), Some("fire"));
        for text in ["kill", "kill ", "kill f", "killer app", "skill set"] {
            assert_eq!(asked(text), None, "{text}");
        }
    }
}
