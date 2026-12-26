//! The firewall and what it lets in.
#[path = "../linux/pages/firewall.rs"]
mod native;

use super::keep::{self, Undo};
use crate::center::{self, Job};
use eframe::egui::{ComboBox, Ui};
use native::{Direction, Policy, Rule, Status};
use std::time::{Duration, Instant};
use wiz_ui::{Button, Icon, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "firewall",
    title: "Firewall",
    words: "security protection incoming ports rules allow block configuration",
    rows: &["Firewall on"],
    show: |ui, shown| shown.state::<Firewall>().show(ui),
};

const READ_INTERVAL: Duration = Duration::from_secs(5);

/// What people want to let in, in their words.
const SERVICES: [(&str, &[&str]); 7] = [
    ("File sharing", &["139,445/tcp", "137,138/udp"]),
    ("Remote desktop", &["3389/tcp"]),
    ("Screen sharing", &["5900/tcp"]),
    ("Remote terminal (SSH)", &["22/tcp"]),
    ("Web server", &["80,443/tcp"]),
    ("Printer sharing", &["631/tcp"]),
    ("KDE Connect", &["1714:1764/tcp", "1714:1764/udp"]),
];

enum Change {
    Done(Result<(), String>),
    Rules(Result<Vec<Rule>, String>),
}

/// A change to what the firewall does with connections from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Turn(bool),
    Incoming(Policy),
}

impl Step {
    /// What it does to someone who is connected from another computer, and the
    /// button to do it all the same. `None` when it cannot end the connection.
    fn cuts(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Turn(true) => Some(("Turning the firewall on", "Turn on anyway")),
            Self::Incoming(Policy::Block) => {
                Some(("Blocking connections from other computers", "Block anyway"))
            }
            Self::Incoming(Policy::Refuse) => {
                Some(("Refusing connections from other computers", "Refuse anyway"))
            }
            Self::Turn(false) | Self::Incoming(Policy::Allow) => None,
        }
    }

    fn take(self, was: Option<bool>) -> Result<(), String> {
        match self {
            Self::Turn(on) => native::turn(on)?,
            Self::Incoming(policy) => native::set_default(Direction::Incoming, policy)?,
        }
        // Only a firewall that was known to be off can be put back.
        if self == Self::Turn(true) && was == Some(false) && keep::remote() {
            keep::start(Undo::new(
                "firewall",
                "The firewall could not be turned off again.",
                || native::turn(false),
            ));
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Firewall {
    status: Option<Status>,
    read: Job<Status>,
    last_read: Option<Instant>,
    change: Job<Change>,
    error: Option<String>,
    /// Only known after a password.
    rules: Option<Vec<Rule>>,
    /// From another computer, a step that can end the connection asks first.
    warned: Option<Step>,
    removing: Option<Rule>,
    service: usize,
    port: String,
    udp: bool,
    /// Rare choices stay closed until asked for.
    more: bool,
}

impl Firewall {
    pub fn show(&mut self, ui: &mut Ui) {
        self.update(ui);
        let (on, incoming, outgoing, logging) = match self.status {
            Some(Status::Here {
                on,
                incoming,
                outgoing,
                logging,
            }) => (on, incoming, outgoing, logging),
            Some(Status::Missing) => {
                return center::muted(ui, "No firewall that can be set up here is installed.");
            }
            Some(Status::Other) => {
                return center::muted(
                    ui,
                    "This system uses firewalld, so change the firewall with its own app.",
                );
            }
            None => return center::waiting(ui, "Reading the firewall"),
        };
        if self.change.busy() {
            center::waiting(ui, "Waiting for the system. It may ask for your password.");
        } else if let Some(error) = &self.error {
            center::warning(ui, error);
        }
        ui.add_enabled_ui(!self.change.busy(), |ui| {
            self.main_card(ui, on, incoming);
            self.add_card(ui);
            self.rules_card(ui);
            if center::more(ui, self.more, |ui| self.more_card(ui, outgoing, logging)) {
                self.more = !self.more;
            }
        });
    }

    fn update(&mut self, ui: &Ui) {
        if let Some(status) = self.read.finished() {
            self.status = Some(status);
        }
        if let Some(change) = self.change.finished() {
            self.error = match change {
                Change::Done(result) => result.err(),
                Change::Rules(Ok(rules)) => {
                    self.rules = Some(rules);
                    None
                }
                Change::Rules(Err(error)) => {
                    // A failed change may have gone half way.
                    self.rules = None;
                    Some(error)
                }
            };
            self.last_read = None;
        }
        if !self.read.busy()
            && self
                .last_read
                .is_none_or(|last| last.elapsed() >= READ_INTERVAL)
        {
            self.last_read = Some(Instant::now());
            self.read.start(ui, native::status);
        }
        ui.ctx().request_repaint_after(READ_INTERVAL);
    }

    fn main_card(&mut self, ui: &mut Ui, on: Option<bool>, incoming: Option<Policy>) {
        settings_card(ui, "Firewall", None, |ui| {
            match on {
                Some(on) => {
                    let mut wanted = on;
                    crate::desktop::switch_row(ui, "Firewall on", &mut wanted);
                    if wanted != on {
                        self.step(ui, Step::Turn(wanted), keep::remote());
                    }
                }
                None => {
                    center::muted(ui, "Whether the firewall is on cannot be read.");
                    ui.horizontal(|ui| {
                        if ui.add(Button::secondary(Icon::Check, "Turn on")).clicked() {
                            self.step(ui, Step::Turn(true), keep::remote());
                        }
                        if ui.add(Button::secondary(Icon::Close, "Turn off")).clicked() {
                            self.step(ui, Step::Turn(false), keep::remote());
                        }
                    });
                }
            }
            ui.label("Connections from other computers");
            if let Some(policy) = policy(ui, incoming) {
                self.step(ui, Step::Incoming(policy), keep::remote());
            }
            let asked = self.warned.is_some_and(|step| step.cuts().is_some());
            center::question(ui, "remote", asked, |ui| self.question(ui));
            center::muted(
                ui,
                "The exceptions further down apply whatever you choose here.",
            );
        });
    }

    fn question(&mut self, ui: &mut Ui) {
        let Some((step, (what, anyway))) = self.warned.and_then(|step| Some((step, step.cuts()?)))
        else {
            return;
        };
        center::warning(ui, &remote_warning(what));
        ui.horizontal(|ui| {
            if ui.add(Button::primary(Icon::Check, anyway)).clicked() {
                self.step(ui, step, false);
            }
            if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                self.warned = None;
            }
        });
    }

    fn more_card(&mut self, ui: &mut Ui, outgoing: Option<Policy>, logging: Option<&'static str>) {
        settings_card(ui, "Outgoing connections and log", None, |ui| {
            ui.label("Connections this computer starts");
            ui.push_id("outgoing", |ui| {
                if let Some(policy) = policy(ui, outgoing) {
                    self.change.start(ui, move || {
                        Change::Done(native::set_default(Direction::Outgoing, policy))
                    });
                }
            });
            center::muted(
                ui,
                "Blocking these stops most programs from reaching the network.",
            );
            let Some(current) = logging else {
                return;
            };
            let mut chosen = current;
            ui.horizontal(|ui| {
                ui.label("Write to the system log");
                let list = ComboBox::from_id_salt("firewall-log")
                    .selected_text(log_level(current))
                    .show_ui(ui, |ui| {
                        for level in native::LOG_LEVELS {
                            ui.selectable_value(&mut chosen, level, log_level(level));
                        }
                    });
                crate::access::name(&list.response, "Write to the system log");
            });
            if chosen != current {
                self.change
                    .start(ui, move || Change::Done(native::set_logging(chosen)));
            }
        });
    }

    fn step(&mut self, ui: &Ui, step: Step, remote: bool) {
        self.warned = (remote && step.cuts().is_some()).then_some(step);
        if self.warned.is_none() {
            let was = match self.status {
                Some(Status::Here { on, .. }) => on,
                _ => None,
            };
            self.change.start(ui, move || Change::Done(step.take(was)));
        }
    }

    fn add_card(&mut self, ui: &mut Ui) {
        settings_card(ui, "Let something in", None, |ui| {
            let mut add = None;
            ui.horizontal(|ui| {
                let list = ComboBox::from_id_salt("firewall-service")
                    .width(200.)
                    .show_index(ui, &mut self.service, SERVICES.len(), |i| SERVICES[i].0);
                crate::access::name(&list, "What to let in");
                if ui.add(Button::secondary(Icon::Plus, "Allow")).clicked() {
                    add = Some(
                        SERVICES[self.service]
                            .1
                            .iter()
                            .map(|p| (*p).to_owned())
                            .collect(),
                    );
                }
            });
            center::muted(
                ui,
                &format!("Ports {}", SERVICES[self.service].1.join(", ")),
            );
            ui.horizontal(|ui| {
                wiz_ui::text_edit(ui, &mut self.port)
                    .hint_text("Port number")
                    .desired_width(120. * crate::sizes::text(ui.ctx()))
                    .show(ui);
                wiz_ui::radio_value(ui, &mut self.udp, false, "TCP");
                wiz_ui::radio_value(ui, &mut self.udp, true, "UDP");
                let port = port(&self.port, self.udp);
                if ui
                    .add_enabled(port.is_some(), Button::secondary(Icon::Plus, "Allow port"))
                    .clicked()
                    && let Some(port) = port
                {
                    self.port.clear();
                    add = Some(vec![port]);
                }
            });
            if !self.port.trim().is_empty() && port(&self.port, self.udp).is_none() {
                center::muted(ui, "A port is a number from 1 to 65535.");
            }
            if let Some(ports) = add {
                self.change
                    .start(ui, move || Change::Rules(native::allow(&ports)));
            }
        });
    }

    fn rules_card(&mut self, ui: &mut Ui) {
        settings_card(ui, "Exceptions", None, |ui| {
            let Some(rules) = &self.rules else {
                if ui
                    .add(Button::secondary(Icon::View, "Show the list"))
                    .clicked()
                {
                    self.change.start(ui, || Change::Rules(native::rules()));
                }
                center::muted(ui, "This needs your password.");
                return;
            };
            if rules.is_empty() {
                center::muted(ui, "There are no exceptions.");
            }
            let mut remove = None;
            for rule in rules {
                let (name, detail) = describe(rule);
                if center::row(ui, &name, &detail, |ui| {
                    ui.add(Button::secondary(Icon::Trash, "Remove")).clicked()
                }) {
                    self.removing = Some(rule.clone());
                }
                if self.removing.as_ref() != Some(rule) {
                    continue;
                }
                center::warning(
                    ui,
                    &format!(
                        "Remove the exception \"{detail}\"? What it lets in or blocks follows the setting above again."
                    ),
                );
                if lets_in(rule) && keep::remote() {
                    center::warning(ui, &remote_warning("Removing this exception"));
                }
                ui.horizontal(|ui| {
                    if ui.add(Button::primary(Icon::Trash, "Remove it")).clicked() {
                        remove = Some(rule.clone());
                    }
                    if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                        self.removing = None;
                    }
                });
            }
            if let Some(rule) = remove {
                self.removing = None;
                self.change
                    .start(ui, move || Change::Rules(native::remove(&rule)));
            }
        });
    }
}

/// The choice for one direction, when it was changed just now.
fn policy(ui: &mut Ui, current: Option<Policy>) -> Option<Policy> {
    let mut chosen = current;
    ui.horizontal_wrapped(|ui| {
        for (policy, name) in [
            (Policy::Block, "Block"),
            (Policy::Refuse, "Refuse and say so"),
            (Policy::Allow, "Allow"),
        ] {
            wiz_ui::radio_value(ui, &mut chosen, Some(policy), name);
        }
    });
    chosen.filter(|_| chosen != current)
}

fn remote_warning(what: &str) -> String {
    format!("You are using this computer from another one. {what} can cut that connection.")
}

/// Whether someone may be connected because of this rule. The remote terminal
/// can be on any port or named by a program, so this does not guess which.
fn lets_in(rule: &Rule) -> bool {
    matches!(rule.0.first().map(String::as_str), Some("allow" | "limit"))
        && rule.0.get(1).is_none_or(|word| word != "out")
}

fn log_level(level: &str) -> &'static str {
    match level {
        "off" => "Nothing",
        "low" => "Blocked connections",
        "medium" => "More detail",
        "high" => "Much detail",
        _ => "Everything",
    }
}

fn port(typed: &str, udp: bool) -> Option<String> {
    let number: u16 = typed.trim().parse().ok().filter(|n| *n > 0)?;
    Some(format!("{number}/{}", if udp { "udp" } else { "tcp" }))
}

/// A rule in words: what it is for, and the rule as the system states it.
fn describe(rule: &Rule) -> (String, String) {
    let detail = rule.0.join(" ");
    let action = match rule.0.first().map(String::as_str) {
        Some("allow") => "Lets in",
        Some("limit") => "Slows down",
        Some("deny" | "reject") => "Blocks",
        _ => "Rule for",
    };
    let target = rule.0.get(1).map_or("", String::as_str);
    let service = SERVICES
        .iter()
        .find(|(_, ports)| rule.0.len() == 2 && ports.contains(&target));
    let what = match service {
        Some((name, _)) => name,
        None if rule.0.len() == 2 => target,
        None => "a special rule",
    };
    (format!("{action} {what}"), detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_ports_are_checked() {
        assert_eq!(port(" 8080 ", false), Some("8080/tcp".into()));
        assert_eq!(port("53", true), Some("53/udp".into()));
        for bad in ["", "0", "65536", "22; rm", "-1"] {
            assert_eq!(port(bad, false), None, "{bad}");
        }
    }

    #[test]
    fn someone_connected_from_elsewhere_is_asked_first() {
        let ctx = eframe::egui::Context::default();
        let _ = ctx.run_ui(Default::default(), |ui| {
            for step in [
                Step::Turn(true),
                Step::Incoming(Policy::Block),
                Step::Incoming(Policy::Refuse),
            ] {
                let mut page = Firewall::default();
                page.step(ui, step, true);
                assert_eq!(page.warned, Some(step));
                assert!(!page.change.busy(), "nothing runs yet");
            }
        });
        assert_eq!(Step::Turn(false).cuts(), None);
        assert_eq!(Step::Incoming(Policy::Allow).cuts(), None);
        let rule = |text: &str| Rule(text.split(' ').map(str::to_owned).collect());
        for open in ["allow 22/tcp", "limit OpenSSH", "allow from 10.0.0.1"] {
            assert!(lets_in(&rule(open)), "{open}");
        }
        for shut in [
            "deny 22/tcp",
            "reject 9/udp",
            "route allow in on eth0",
            "allow out 53",
        ] {
            assert!(!lets_in(&rule(shut)), "{shut}");
        }
    }

    #[test]
    fn rules_are_named_by_their_service() {
        let rule = |text: &str| Rule(text.split(' ').map(str::to_owned).collect());
        assert_eq!(
            describe(&rule("allow 22/tcp")).0,
            "Lets in Remote terminal (SSH)"
        );
        assert_eq!(describe(&rule("deny 9/udp")).0, "Blocks 9/udp");
        assert_eq!(
            describe(&rule("allow from 10.0.0.1 to any")).0,
            "Lets in a special rule"
        );
    }
}
