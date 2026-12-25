//! The last lines of the program's own log, as they can be sent to someone.
use crate::{Action, center};
use eframe::egui::{RichText, TextEdit, Ui};
use shellwiz::entry::{Entry, Kind};
use wiz_ui::{Button, Icon, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "problems",
    title: "Problems",
    words: "log error crash report copy trouble help support messages",
    rows: &[],
    show,
};

const LINES: usize = 200;

/// What is read once, off the frame.
#[derive(Clone, Default)]
struct Read {
    lines: Vec<String>,
    system: String,
    graphics: Vec<String>,
    private: Vec<String>,
}

#[derive(Default)]
struct Page {
    read: Option<Read>,
    job: center::Job<Read>,
    find: String,
    /// The text, and the filter and scale it was made with.
    made: Option<(String, String)>,
    copied: bool,
}

/// The entries of a log, newest first. A line without a time belongs to the
/// one before it.
fn newest(log: &str) -> Vec<String> {
    let timed = |line: &str| {
        let time = line.as_bytes().get(..8);
        time.is_some_and(|time| time[2] == b':' && time[5] == b':')
    };
    let mut entries: Vec<Vec<&str>> = Vec::new();
    for line in log.lines() {
        match entries.last_mut() {
            Some(entry) if !timed(line) => entry.push(line),
            _ => entries.push(vec![line]),
        }
    }
    let mut found = Vec::new();
    for entry in entries.into_iter().rev() {
        found.extend(entry.into_iter().map(str::to_owned));
        if found.len() >= LINES {
            break;
        }
    }
    found.truncate(LINES);
    found
}

/// Time and process stay as they are, and the rest is cleaned.
fn cleaned(line: &str, private: &[String]) -> String {
    let at = line
        .find("] ")
        .filter(|_| line.starts_with(|c: char| c.is_ascii_digit()));
    let (start, rest) = line.split_at(at.map_or(0, |at| at + 2));
    format!("{start}{}", crate::keeper::scrub::line(rest, private))
}

/// The text that is shown, which is exactly the text that is copied.
fn report(read: &Read, find: &str, scale: f32) -> String {
    let session = session();
    let mut lines = vec![
        format!("Version: {}", env!("CARGO_PKG_VERSION")),
        format!("System: {}", read.system),
        format!("Session: {session}"),
    ];
    for card in &read.graphics {
        lines.push(format!(
            "Graphics: {}",
            crate::keeper::scrub::line(card, &read.private)
        ));
    }
    lines.push(format!("Scale: {:.0} %", scale * 100.));
    lines.push(String::new());
    let find = find.trim().to_lowercase();
    lines.extend(
        read.lines
            .iter()
            .map(|line| cleaned(line, &read.private))
            .filter(|line| line.to_lowercase().contains(&find)),
    );
    lines.join("\n")
}

#[cfg(target_os = "linux")]
fn session() -> String {
    let set = |name| std::env::var(name).unwrap_or_default();
    let whole = if crate::session::own() {
        "whole desktop"
    } else {
        "taskbar on another desktop"
    };
    format!(
        "{}, {}, {whole}",
        set("XDG_SESSION_TYPE"),
        set("XDG_CURRENT_DESKTOP")
    )
}

#[cfg(not(target_os = "linux"))]
fn session() -> String {
    "desktop".into()
}

/// The names of this computer and its people, and of networks.
fn private() -> Vec<String> {
    let mut names = vec![shellwiz::person().to_owned()];
    names.extend(shellwiz::person().split_whitespace().map(str::to_owned));
    for name in ["USER", "USERNAME", "LOGNAME", "COMPUTERNAME", "HOSTNAME"] {
        names.extend(std::env::var(name).ok());
    }
    names.extend(
        std::env::home_dir()
            .and_then(|home| Some(home.file_name()?.to_string_lossy().into_owned())),
    );
    #[cfg(target_os = "linux")]
    {
        names.extend(std::fs::read_to_string("/proc/sys/kernel/hostname").ok());
        for arguments in [
            &["-t", "-f", "NAME", "connection", "show"][..],
            &[
                "-t", "-f", "SSID", "device", "wifi", "list", "--rescan", "no",
            ],
        ] {
            let found = std::process::Command::new("nmcli").args(arguments).output();
            if let Ok(found) = found {
                let text = String::from_utf8_lossy(&found.stdout);
                names.extend(text.lines().map(|name| name.replace("\\:", ":")));
            }
        }
    }
    names.retain(|name| name.trim().chars().count() > 1);
    // The longest first, so that a part of a name does not leave the rest.
    names.sort_by_key(|name| std::cmp::Reverse(name.len()));
    names
}

#[cfg(target_os = "linux")]
fn computer() -> (String, Vec<String>) {
    let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let name = release
        .lines()
        .find_map(|line| line.strip_prefix("PRETTY_NAME="))
        .map_or("Linux", |name| name.trim_matches('"'));
    let found = super::hardware::native::read();
    let cards = found
        .items
        .iter()
        .filter(|item| item.group.contains("Graphics"));
    let cards = cards.map(|item| format!("{} {}", item.name, item.driver));
    (name.to_owned(), cards.collect())
}

#[cfg(not(target_os = "linux"))]
fn computer() -> (String, Vec<String>) {
    (std::env::consts::OS.to_owned(), Vec::new())
}

fn read() -> Read {
    let log = shellwiz::log_path();
    let text = |path: &std::path::Path| {
        std::fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    };
    let all = log.map_or_else(String::new, |log| {
        let old = text(&log.with_extension("old.log")).unwrap_or_default();
        old + &text(&log).unwrap_or_default()
    });
    let (system, graphics) = computer();
    Read {
        lines: newest(&all),
        system,
        graphics,
        private: private(),
    }
}

fn show(ui: &mut Ui, shown: &mut super::Shown<'_>) {
    let titles = shown.model.tasks.iter().map(|task| task.title.clone());
    let titles: Vec<_> = titles.collect();
    let scale = ui.ctx().pixels_per_point();
    let page: &mut Page = shown.views.pages.get();
    if let Some(mut read) = page.job.finished() {
        read.private.splice(0..0, titles);
        page.read = Some(read);
        page.made = None;
    }
    if page.read.is_none() && !page.job.busy() {
        page.job.start(ui, read);
    }
    let Some(found) = &page.read else {
        return center::waiting(ui, "Reading the log");
    };
    let key = format!("{scale} {}", page.find);
    if page.made.as_ref().is_none_or(|(made, _)| *made != key) {
        page.made = Some((key, report(found, &page.find, scale)));
        page.copied = false;
    }
    let text = page.made.as_ref().map_or("", |(_, text)| text.as_str());
    let mut open = false;
    ui.horizontal(|ui| {
        if ui
            .add(Button::primary(Icon::Copy, "Copy for a report"))
            .clicked()
        {
            ui.ctx().copy_text(text.to_owned());
            page.copied = true;
        }
        open = ui
            .add(Button::secondary(Icon::Folder, "Open the folder"))
            .clicked();
        if page.copied {
            center::muted(ui, "Copied.");
        }
    });
    center::muted(
        ui,
        "Newest first. What is below is what gets copied. Names, addresses and paths are taken \
         out, but read it before you send it.",
    );
    ui.add(TextEdit::singleline(&mut page.find).hint_text("Filter"));
    settings_card(ui, "Report", None, |ui| {
        ui.label(RichText::new(text).monospace().small());
    });
    if open
        && let Some(folder) = shellwiz::log_path().and_then(|log| Some(log.parent()?.to_owned()))
    {
        shown.action = Some(Action::Launch(Entry {
            label: "Log".into(),
            path: folder,
            kind: Kind::Folder,
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_entry_is_first_and_keeps_its_lines_together() {
        let log = "10:00:00  [1] one\n10:00:01  [1] two\nmore of two\n10:00:02  [2] three\n";
        assert_eq!(
            newest(log),
            [
                "10:00:02  [2] three",
                "10:00:01  [1] two",
                "more of two",
                "10:00:00  [1] one"
            ]
        );
        let long: String = (0..500).map(|n| format!("10:00:00  [1] {n}\n")).collect();
        let found = newest(&long);
        assert_eq!(found.len(), LINES);
        assert!(found[0].ends_with(" 499"));
    }

    #[test]
    fn the_report_has_what_helps_and_nothing_private() {
        let read = Read {
            lines: vec![
                "10:00:01  [7] Reading /home/anna/x".into(),
                "10:00:00  [7] Hello anna".into(),
            ],
            system: "Made-up Linux 1".into(),
            graphics: vec!["Card i915".into()],
            private: vec!["anna".into()],
        };
        let text = report(&read, "", 1.25);
        for wanted in [
            "Version: ",
            "System: Made-up Linux 1",
            "Graphics: Card i915",
            "Scale: 125 %",
            "10:00:01  [7] Reading [removed]",
            "10:00:00  [7] Hello [removed]",
        ] {
            assert!(text.contains(wanted), "{wanted} in {text}");
        }
        assert!(!text.contains("anna"), "{text}");
        assert!(!report(&read, "hello", 1.).contains("Reading"));
    }
}
