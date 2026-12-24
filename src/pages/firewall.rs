//! The firewall and what it lets in.
#[path = "../linux/pages/firewall.rs"]
mod native;

use crate::center::{self, Job};
use eframe::egui::{ComboBox, Ui};
use native::{Direction, Policy, Rule, Status};
use std::time::{Duration, Instant};
use wiz_ui::{Button, Icon, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "firewall",
    title: "Firewall",
    words: "security protection incoming ports rules allow block",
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

#[derive(Default)]
pub struct Firewall {
    status: Option<Status>,
    read: Job<Status>,
    last_read: Option<Instant>,
    change: Job<Change>,
    error: Option<String>,
    /// Only known after a password.
    rules: Option<Vec<Rule>>,
    /// Turning on from another computer asks first.
    warned: bool,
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
                        self.turn(ui, wanted);
                    }
                }
                None => {
                    center::muted(ui, "Whether the firewall is on cannot be read.");
                    ui.horizontal(|ui| {
                        if ui.add(Button::secondary(Icon::Check, "Turn on")).clicked() {
                            self.turn(ui, true);
                        }
                        if ui.add(Button::secondary(Icon::Close, "Turn off")).clicked() {
                            self.turn(ui, false);
                        }
                    });
                }
            }
            if self.warned {
                center::warning(
                    ui,
                    "You are using this computer from another one. Turning the firewall on can cut that connection.",
                );
                ui.horizontal(|ui| {
                    if ui
                        .add(Button::primary(Icon::Check, "Turn on anyway"))
                        .clicked()
                    {
                        self.warned = false;
                        self.change.start(ui, || Change::Done(native::turn(true)));
                    }
                    if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                        self.warned = false;
                    }
                });
            }
            ui.label("Connections from other computers");
            self.policy(ui, Direction::Incoming, incoming);
            center::muted(
                ui,
                "The exceptions further down apply whatever you choose here.",
            );
        });
    }

    fn policy(&mut self, ui: &mut Ui, direction: Direction, current: Option<Policy>) {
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
        if chosen != current
            && let Some(policy) = chosen
        {
            self.change.start(ui, move || {
                Change::Done(native::set_default(direction, policy))
            });
        }
    }

    fn more_card(&mut self, ui: &mut Ui, outgoing: Option<Policy>, logging: Option<&'static str>) {
        settings_card(ui, "Outgoing connections and log", None, |ui| {
            ui.label("Connections this computer starts");
            ui.push_id("outgoing", |ui| {
                self.policy(ui, Direction::Outgoing, outgoing);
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
                ComboBox::from_id_salt("firewall-log")
                    .selected_text(log_level(current))
                    .show_ui(ui, |ui| {
                        for level in native::LOG_LEVELS {
                            ui.selectable_value(&mut chosen, level, log_level(level));
                        }
                    });
            });
            if chosen != current {
                self.change
                    .start(ui, move || Change::Done(native::set_logging(chosen)));
            }
        });
    }

    fn turn(&mut self, ui: &Ui, on: bool) {
        if on && native::remote_session() {
            self.warned = true;
            return;
        }
        self.warned = false;
        self.change
            .start(ui, move || Change::Done(native::turn(on)));
    }

    fn add_card(&mut self, ui: &mut Ui) {
        settings_card(ui, "Let something in", None, |ui| {
            let mut add = None;
            ui.horizontal(|ui| {
                ComboBox::from_id_salt("firewall-service")
                    .width(200.)
                    .show_index(ui, &mut self.service, SERVICES.len(), |i| SERVICES[i].0);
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
                    .desired_width(120.)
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
